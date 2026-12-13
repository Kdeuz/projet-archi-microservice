//! Tests d'intégration de `core` : retrait d'un message et journal d'audit (E03-REQ-33 à 38).

mod support;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

struct Trio {
    a: Uuid,
    b: Uuid,
    c: Uuid,
    t: Uuid,
    space: Uuid,
    conv: Uuid,
}

/// A ami de B et de C ; T étranger. Groupe A (admin), B, C.
async fn trio(core: &Core) -> Trio {
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    let c = core.user("carol").await;
    let t = core.user("tom").await;
    core.make_friends(a, b, "bob").await;
    core.make_friends(a, c, "carol").await;
    let r = core
        .call(
            "POST",
            "/groups",
            a,
            Some(json!({ "member_ids": [b, c], "name": null })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    Trio {
        a,
        b,
        c,
        t,
        space: r.body["space_id"].as_str().unwrap().parse().unwrap(),
        conv: r.body["conversation_id"].as_str().unwrap().parse().unwrap(),
    }
}

fn msg_path(conv: Uuid, id: &str) -> String {
    format!("/conversations/{conv}/messages/{id}")
}

fn removal(conv: Uuid, id: &str) -> String {
    format!("{}/removal", msg_path(conv, id))
}

fn id_of(r: &Reply) -> String {
    r.body["id"].as_str().unwrap().to_string()
}

async fn audit_rows(core: &Core) -> i64 {
    core.count("SELECT count(*) FROM audit_log").await
}

async fn conv_seq(core: &Core, conv: Uuid) -> i64 {
    sqlx::query_scalar("SELECT seq FROM conversations WHERE id = $1")
        .bind(conv)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn state_of(core: &Core, id: &str) -> (String, Option<String>) {
    sqlx::query_as("SELECT state, content FROM messages WHERE id = $1")
        .bind(id.parse::<Uuid>().unwrap())
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn remove_as(core: &Core, user: Uuid, conv: Uuid, id: &str) -> Reply {
    core.call("POST", &removal(conv, id), user, None).await
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn removes_sent_and_edited_message(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    for edit in [false, true] {
        let m = core.say(g.b, g.conv, "secret").await;
        let id = id_of(&m);
        if edit {
            let e = core
                .call(
                    "PATCH",
                    &msg_path(g.conv, &id),
                    g.b,
                    Some(json!({ "content": "secret 2" })),
                )
                .await;
            assert_eq!(e.status, StatusCode::OK);
        }
        let before = conv_seq(&core, g.conv).await;
        let mut frames = core.frames(&[g.a, g.b, g.c]).await;
        let r = remove_as(&core, g.a, g.conv, &id).await;
        assert_eq!(r.status, StatusCode::NO_CONTENT);
        let (state, content) = state_of(&core, &id).await;
        assert_eq!((state.as_str(), content), ("removed", None));
        let (seq, last, removed_at): (i64, i64, Option<String>) = sqlx::query_as(
            "SELECT (SELECT seq FROM conversations WHERE id = $1), last_change_seq, removed_at::text \
             FROM messages WHERE id = $2",
        )
        .bind(g.conv)
        .bind(id.parse::<Uuid>().unwrap())
        .fetch_one(&core.pool)
        .await
        .unwrap();
        assert_eq!(seq, before + 1);
        assert_eq!(last, seq);
        assert!(removed_at.is_some());
        for u in [g.a, g.b, g.c] {
            let f = frames.next(u).await;
            assert_eq!(f["type"], json!("message.updated"));
            assert_eq!(f["data"]["conversation_id"], json!(g.conv));
            assert_eq!(f["data"]["seq"], json!(seq));
            assert_eq!(f["data"]["message"]["state"], json!("removed"));
            assert_eq!(f["data"]["message"]["content"], Value::Null);
        }
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn removed_message_reads_without_content(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let id = id_of(&core.say(g.b, g.conv, "secret").await);
    assert_eq!(
        remove_as(&core, g.a, g.conv, &id).await.status,
        StatusCode::NO_CONTENT
    );
    let h = core
        .get(&format!("/conversations/{}/messages", g.conv), g.b)
        .await;
    assert_eq!(h.status, StatusCode::OK);
    let m = &h.body["messages"][0];
    assert_eq!(m["id"], json!(id));
    assert_eq!(m["state"], json!("removed"));
    assert_eq!(m["content"], Value::Null);
    let c = core
        .get(
            &format!("/conversations/{}/changes?after_seq=0", g.conv),
            g.b,
        )
        .await;
    assert_eq!(c.status, StatusCode::OK);
    let entry = c.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == json!(id))
        .expect("message dans /changes");
    assert_eq!(entry["state"], json!("removed"));
    assert_eq!(entry["content"], Value::Null);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn writes_one_audit_row(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let id = id_of(&core.say(g.b, g.conv, "secret").await);
    remove_as(&core, g.a, g.conv, &id).await;
    let row: (
        Uuid,
        String,
        Uuid,
        String,
        Option<Uuid>,
        Option<Uuid>,
        Value,
    ) = sqlx::query_as(
        "SELECT space_id, actor_kind, actor_id, action, target_user_id, target_message_id, details \
         FROM audit_log",
    )
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!(row.0, g.space);
    assert_eq!(row.1, "user");
    assert_eq!(row.2, g.a);
    assert_eq!(row.3, "message.removed");
    assert_eq!(row.4, None);
    assert_eq!(row.5, Some(id.parse().unwrap()));
    assert_eq!(row.6, json!({}));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn repeat_is_a_no_op(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let id = id_of(&core.say(g.b, g.conv, "x").await);
    remove_as(&core, g.a, g.conv, &id).await;
    let seq = conv_seq(&core, g.conv).await;
    let mut frames = core.frames(&[g.a, g.b, g.c]).await;
    let r = remove_as(&core, g.a, g.conv, &id).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(conv_seq(&core, g.conv).await, seq);
    assert_eq!(audit_rows(&core).await, 1);
    for u in [g.a, g.b, g.c] {
        frames.none(u).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleted_message_cannot_be_removed(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let id = id_of(&core.say(g.b, g.conv, "x").await);
    let d = core.call("DELETE", &msg_path(g.conv, &id), g.b, None).await;
    assert_eq!(d.status, StatusCode::NO_CONTENT);
    let seq = conv_seq(&core, g.conv).await;
    let mut frames = core.frames(&[g.a, g.b, g.c]).await;
    let r = remove_as(&core, g.a, g.conv, &id).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.body["code"], json!("message_deleted"));
    assert_eq!(audit_rows(&core).await, 0);
    assert_eq!(conv_seq(&core, g.conv).await, seq);
    for u in [g.a, g.b, g.c] {
        frames.none(u).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn non_admin_is_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let id = id_of(&core.say(g.c, g.conv, "x").await);
    let seq = conv_seq(&core, g.conv).await;
    let mut frames = core.frames(&[g.a, g.b, g.c]).await;
    let r = remove_as(&core, g.b, g.conv, &id).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.body["code"], json!("permission_denied"));
    // Un identifiant inconnu donne le même refus : l'administrateur se contrôle avant le message.
    let r = remove_as(&core, g.b, g.conv, &Uuid::now_v7().to_string()).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(
        state_of(&core, &id).await,
        ("sent".into(), Some("x".into()))
    );
    assert_eq!(conv_seq(&core, g.conv).await, seq);
    assert_eq!(audit_rows(&core).await, 0);
    for u in [g.a, g.b, g.c] {
        frames.none(u).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn dm_removal_is_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, a, b) = core.open_dm("alice", "bob").await;
    let id = id_of(&core.say(b, conv, "x").await);
    let seq = conv_seq(&core, conv).await;
    let mut frames = core.frames(&[a, b]).await;
    let r = remove_as(&core, a, conv, &id).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.body["code"], json!("permission_denied"));
    assert_eq!(state_of(&core, &id).await.0, "sent");
    assert_eq!(audit_rows(&core).await, 0);
    assert_eq!(conv_seq(&core, conv).await, seq);
    for u in [a, b] {
        frames.none(u).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn stranger_and_bad_ids_get_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let id = id_of(&core.say(g.b, g.conv, "x").await);
    let other = trio_other(&core, g.a).await;
    let seq = conv_seq(&core, g.conv).await;
    let mut frames = core.frames(&[g.a, g.b, g.c, g.t]).await;
    let r = remove_as(&core, g.t, g.conv, &id).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.body["code"], json!("not_found"));
    // Message d'une autre conversation.
    let r = remove_as(&core, g.a, other, &id).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    for bad in [Uuid::now_v7().to_string(), "pas-un-uuid".to_string()] {
        let r = remove_as(&core, g.a, g.conv, &bad).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(state_of(&core, &id).await.0, "sent");
    assert_eq!(audit_rows(&core).await, 0);
    assert_eq!(conv_seq(&core, g.conv).await, seq);
    for u in [g.a, g.b, g.c, g.t] {
        frames.none(u).await;
    }
}

/// Second groupe dont `a` est l'administrateur.
async fn trio_other(core: &Core, a: Uuid) -> Uuid {
    let d = core.user("dave").await;
    core.make_friends(a, d, "dave").await;
    let r = core
        .call("POST", "/groups", a, Some(json!({ "member_ids": [d] })))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    r.body["conversation_id"].as_str().unwrap().parse().unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn removed_message_is_frozen(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let id = id_of(&core.say(g.b, g.conv, "x").await);
    remove_as(&core, g.a, g.conv, &id).await;
    let e = core
        .call(
            "PATCH",
            &msg_path(g.conv, &id),
            g.b,
            Some(json!({ "content": "y" })),
        )
        .await;
    assert_eq!(e.status, StatusCode::CONFLICT);
    assert_eq!(e.body["code"], json!("message_removed"));
    let d = core.call("DELETE", &msg_path(g.conv, &id), g.b, None).await;
    assert_eq!(d.status, StatusCode::CONFLICT);
    assert_eq!(d.body["code"], json!("message_removed"));
    assert_eq!(state_of(&core, &id).await.0, "removed");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn audit_failure_rolls_everything_back(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let id = id_of(&core.say(g.b, g.conv, "x").await);
    sqlx::query("ALTER TABLE audit_log ADD CONSTRAINT forced_failure CHECK (false) NOT VALID")
        .execute(&core.pool)
        .await
        .unwrap();
    let seq = conv_seq(&core, g.conv).await;
    let mut frames = core.frames(&[g.a, g.b, g.c]).await;
    let r = remove_as(&core, g.a, g.conv, &id).await;
    assert_eq!(r.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        state_of(&core, &id).await,
        ("sent".into(), Some("x".into()))
    );
    assert_eq!(conv_seq(&core, g.conv).await, seq);
    assert_eq!(audit_rows(&core).await, 0);
    for u in [g.a, g.b, g.c] {
        frames.none(u).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn audit_log_has_no_foreign_key(pool: PgPool) {
    let core = Core::new(pool).await;
    let n = core
        .count(
            "SELECT count(*) FROM pg_constraint WHERE conrelid = 'audit_log'::regclass AND contype = 'f'",
        )
        .await;
    assert_eq!(n, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn audit_log_rights_are_reduced(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let id = id_of(&core.say(g.b, g.conv, "x").await);
    remove_as(&core, g.a, g.conv, &id).await;
    for sql in ["DELETE FROM audit_log", "TRUNCATE audit_log"] {
        let err = sqlx::query(sql).execute(&core.pool).await.unwrap_err();
        assert!(err.to_string().contains("append-only"), "{err}");
    }
    assert_eq!(audit_rows(&core).await, 1);
    let mut grants: Vec<String> = sqlx::query_scalar(
        "SELECT a.privilege_type FROM pg_class c, aclexplode(c.relacl) a \
         WHERE c.relname = 'audit_log' AND a.grantee = c.relowner",
    )
    .fetch_all(&core.pool)
    .await
    .unwrap();
    grants.sort();
    assert_eq!(grants, ["INSERT", "SELECT", "UPDATE"]);
}

#[sqlx::test(migrations = false)]
async fn migration_keeps_dm_messages(pool: PgPool) {
    MIGRATOR.run_to(11, &pool).await.unwrap();
    let conv = Uuid::now_v7();
    let (low, high) = (Uuid::from_u128(1), Uuid::from_u128(2));
    sqlx::query("INSERT INTO conversations (id, kind, seq) VALUES ($1, 'dm', 3)")
        .bind(conv)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO dm_pairs (conversation_id, user_low, user_high) VALUES ($1, $2, $3)")
        .bind(conv)
        .bind(low)
        .bind(high)
        .execute(&pool)
        .await
        .unwrap();
    for (n, (state, content)) in [
        ("sent", Some("a")),
        ("edited", Some("b")),
        ("deleted", None),
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query(
            "INSERT INTO messages (id, conversation_id, seq, last_change_seq, author_id, state, content, idempotency_key) \
             VALUES ($1, $2, $3, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::now_v7())
        .bind(conv)
        .bind(n as i64 + 1)
        .bind(low)
        .bind(state)
        .bind(content)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
    }
    MIGRATOR.run(&pool).await.unwrap();
    let rows: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT state, content FROM messages ORDER BY seq")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        rows,
        [
            ("sent".to_string(), Some("a".to_string())),
            ("edited".to_string(), Some("b".to_string())),
            ("deleted".to_string(), None),
        ]
    );
}
