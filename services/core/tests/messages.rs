//! Tests d'intégration de `core` : MP, messages, rattrapage, sonde OKR-1. Harnais dans `support`.

mod support;

use std::time::Duration;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use core_service::{MIGRATOR, probe};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use support::*;

/// A et B amis, leur MP ouvert.
async fn dm(core: &Core) -> (Uuid, Uuid, Uuid) {
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    core.make_friends(a, b, "bob").await;
    let r = core
        .call("POST", "/dms", a, Some(json!({ "user_id": b })))
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    let conv = r.body["conversation_id"].as_str().unwrap().parse().unwrap();
    (a, b, conv)
}

fn raw(
    user: Uuid,
    method: &str,
    path: &str,
    key: Option<&str>,
    body: Option<Value>,
) -> Request<Body> {
    let t = token(7, KID, "messagerie", user, now() + 900);
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::COOKIE, format!("access_token={t}"));
    if let Some(k) = key {
        req = req.header("Idempotency-Key", k);
    }
    let body = match body {
        Some(b) => {
            req = req.header(header::CONTENT_TYPE, "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    req.body(body).unwrap()
}

async fn post(core: &Core, user: Uuid, conv: Uuid, content: &str) -> Reply {
    let key = Uuid::now_v7().to_string();
    post_key(core, user, conv, content, Some(&key)).await
}

async fn post_key(core: &Core, user: Uuid, conv: Uuid, content: &str, key: Option<&str>) -> Reply {
    core.send(raw(
        user,
        "POST",
        &format!("/conversations/{conv}/messages"),
        key,
        Some(json!({ "content": content })),
    ))
    .await
}

fn msg_path(conv: Uuid, id: &Value) -> String {
    format!("/conversations/{conv}/messages/{}", id.as_str().unwrap())
}

async fn unfriend(core: &Core, a: Uuid, b: Uuid) {
    let r = core.call("DELETE", &format!("/friends/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn open_dm_twice_gives_201_then_200(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let r = core
        .call("POST", "/dms", a, Some(json!({ "user_id": b })))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["conversation_id"], json!(conv));
    let r = core
        .call("POST", "/dms", b, Some(json!({ "user_id": a })))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["conversation_id"], json!(conv));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn open_dm_refuses_self_and_non_friends(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, _) = dm(&core).await;
    let c = core.user("carol").await;
    let r = core
        .call("POST", "/dms", a, Some(json!({ "user_id": a })))
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
    );
    let r = core
        .call("POST", "/dms", a, Some(json!({ "user_id": c })))
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("dm_refused"))
    );
    unfriend(&core, a, b).await;
    let r = core
        .call("POST", "/dms", a, Some(json!({ "user_id": b })))
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("dm_refused"))
    );
    // Blocage dans un sens, puis dans l'autre.
    core.make_friends(a, b, "bob").await;
    core.call("PUT", &format!("/blocks/{a}"), b, None).await;
    for who in [a, b] {
        let other = if who == a { b } else { a };
        let r = core
            .call("POST", "/dms", who, Some(json!({ "user_id": other })))
            .await;
        assert_eq!(r.body["code"].as_str(), Some("dm_refused"));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn third_party_gets_404_on_every_route(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, _b, conv) = dm(&core).await;
    let c = core.user("carol").await;
    let m = post(&core, a, conv, "salut").await.body;
    let path = msg_path(conv, &m["id"]);
    let cases = [
        core.get(&format!("/conversations/{conv}/messages"), c)
            .await,
        core.get(&format!("/conversations/{conv}/changes"), c).await,
        core.get(&format!("/conversations/{conv}/changes?after_seq=0"), c)
            .await,
        // Ni clé, ni corps valide : le 404 passe avant.
        post_key(&core, c, conv, "x", None).await,
        core.call(
            "POST",
            &format!("/conversations/{conv}/messages"),
            c,
            Some(json!({})),
        )
        .await,
        core.call("PATCH", &path, c, Some(json!({ "content": "x" })))
            .await,
        core.call("DELETE", &path, c, None).await,
        core.get("/conversations/pas-un-uuid/messages", c).await,
        core.get(&format!("/conversations/{}/messages", Uuid::now_v7()), c)
            .await,
    ];
    for r in cases {
        assert_eq!(
            (r.status, r.body["code"].as_str()),
            (StatusCode::NOT_FOUND, Some("not_found"))
        );
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn send_persists_then_delivers_to_both(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let mut frames = core.frames(&[a, b]).await;
    let r = post(&core, a, conv, "bonjour").await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.body["seq"], json!(1));
    assert_eq!(r.body["state"], json!("sent"));
    assert_eq!(r.body["content"], json!("bonjour"));
    assert_eq!(r.body["author_id"], json!(a));
    assert_eq!(core.count("SELECT count(*) FROM messages").await, 1);
    for user in [a, b] {
        let f = frames.next(user).await;
        assert_eq!(f["type"], json!("message.created"));
        assert_eq!(f["data"]["seq"], json!(1));
        assert_eq!(f["data"]["conversation_id"], json!(conv));
        assert_eq!(f["data"]["message"], r.body);
    }
    let r2 = post(&core, b, conv, "salut").await;
    assert_eq!(r2.body["seq"], json!(2));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn twenty_concurrent_sends_get_seq_1_to_20(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let sends = (0..20).map(|i| {
        let core = &core;
        let who = if i % 2 == 0 { a } else { b };
        async move { post(core, who, conv, &format!("m{i}")).await }
    });
    let replies = futures_util::future::join_all(sends).await;
    assert!(replies.iter().all(|r| r.status == StatusCode::CREATED));
    let seqs: Vec<i64> = sqlx::query_scalar("SELECT seq FROM messages ORDER BY seq")
        .fetch_all(&core.pool)
        .await
        .unwrap();
    assert_eq!(seqs, (1..=20).collect::<Vec<i64>>());
    assert_eq!(core.count("SELECT seq FROM conversations").await, 20);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn content_and_key_are_validated(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, _b, conv) = dm(&core).await;
    let code = |r: &Reply| (r.status, r.body["code"].as_str().map(str::to_owned));
    let r = post(&core, a, conv, "   ").await;
    assert_eq!(
        code(&r),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("message_empty".into())
        )
    );
    let r = post(&core, a, conv, "a\0b").await;
    assert_eq!(
        code(&r),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("validation_failed".into())
        )
    );
    let r = post(&core, a, conv, &"😀".repeat(2001)).await;
    assert_eq!(
        code(&r),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("message_too_long".into())
        )
    );
    assert_eq!(
        post(&core, a, conv, &"😀".repeat(2000)).await.status,
        StatusCode::CREATED
    );
    for key in [None, Some("pas-un-uuid")] {
        let r = post_key(&core, a, conv, "x", key).await;
        assert_eq!(
            code(&r),
            (
                StatusCode::BAD_REQUEST,
                Some("idempotency_key_required".into())
            )
        );
    }
    assert_eq!(core.count("SELECT count(*) FROM messages").await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn replayed_key_returns_first_message_without_new_seq_or_frame(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let key = Uuid::now_v7().to_string();
    let first = post_key(&core, a, conv, "un", Some(&key)).await;
    let mut frames = core.frames(&[a, b]).await;
    let again = post_key(&core, a, conv, "deux", Some(&key)).await;
    assert_eq!(again.status, StatusCode::CREATED);
    assert_eq!(again.body, first.body);
    assert_eq!(core.count("SELECT count(*) FROM messages").await, 1);
    assert_eq!(core.count("SELECT seq FROM conversations").await, 1);
    frames.none(a).await;
    frames.none(b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn edit_bumps_change_seq_and_needs_friendship(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let m = post(&core, a, conv, "avant").await.body;
    let mut frames = core.frames(&[a, b]).await;
    let path = msg_path(conv, &m["id"]);
    let r = core
        .call("PATCH", &path, a, Some(json!({ "content": "après" })))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["state"], json!("edited"));
    assert_eq!(r.body["content"], json!("après"));
    assert_eq!(r.body["seq"], json!(1));
    assert_eq!(r.body["last_change_seq"], json!(2));
    assert!(r.body["edited_at"].is_string());
    for user in [a, b] {
        let f = frames.next(user).await;
        assert_eq!(f["type"], json!("message.updated"));
        assert_eq!(f["data"]["seq"], json!(2));
        assert_eq!(f["data"]["message"], r.body);
    }
    let r = core
        .call("PATCH", &path, a, Some(json!({ "content": " " })))
        .await;
    assert_eq!(r.body["code"].as_str(), Some("message_empty"));
    unfriend(&core, a, b).await;
    let r = core
        .call("PATCH", &path, a, Some(json!({ "content": "x" })))
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("dm_refused"))
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn delete_erases_content_everywhere(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let m = post(&core, a, conv, "secret").await.body;
    let mut frames = core.frames(&[a, b]).await;
    let path = msg_path(conv, &m["id"]);
    let r = core.call("DELETE", &path, a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    for user in [a, b] {
        let f = frames.next(user).await;
        assert_eq!(f["type"], json!("message.updated"));
        assert_eq!(f["data"]["seq"], json!(2));
        assert_eq!(f["data"]["message"]["state"], json!("deleted"));
        assert_eq!(f["data"]["message"]["content"], Value::Null);
    }
    let stored: Option<String> = sqlx::query_scalar("SELECT content FROM messages")
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert!(stored.is_none());
    for user in [a, b] {
        let h = core
            .get(&format!("/conversations/{conv}/messages"), user)
            .await;
        assert_eq!(h.body["messages"][0]["content"], Value::Null);
        assert_eq!(h.body["messages"][0]["state"], json!("deleted"));
        assert_eq!(h.body["messages"][0]["last_change_seq"], json!(2));
        let c = core
            .get(&format!("/conversations/{conv}/changes?after_seq=1"), user)
            .await;
        assert_eq!(c.body["messages"][0]["content"], Value::Null);
        let l = core.get("/conversations", user).await;
        assert_eq!(
            l.body["conversations"][0]["last_message"]["content"],
            Value::Null
        );
        assert_eq!(
            l.body["conversations"][0]["last_message"]["state"],
            json!("deleted")
        );
    }
    // Rejeu : 204, ni seq ni trame. Puis suppression sans amitié.
    assert_eq!(
        core.call("DELETE", &path, a, None).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(core.count("SELECT seq FROM conversations").await, 2);
    frames.none(a).await;
    frames.none(b).await;
    unfriend(&core, a, b).await;
    assert_eq!(
        core.call("DELETE", &path, a, None).await.status,
        StatusCode::NO_CONTENT
    );
    let m2 = {
        core.make_friends(a, b, "bob").await;
        post(&core, a, conv, "autre").await.body
    };
    unfriend(&core, a, b).await;
    let r = core
        .call("DELETE", &msg_path(conv, &m2["id"]), a, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.count("SELECT seq FROM conversations").await, 4);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn author_deleted_and_elsewhere_rules(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let c = core.user("carol").await;
    core.make_friends(a, c, "carol").await;
    let other: Uuid = core
        .call("POST", "/dms", a, Some(json!({ "user_id": c })))
        .await
        .body["conversation_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let m = post(&core, a, conv, "x").await.body;
    let path = msg_path(conv, &m["id"]);
    for r in [
        core.call("PATCH", &path, b, Some(json!({ "content": "y" })))
            .await,
        core.call("DELETE", &path, b, None).await,
    ] {
        assert_eq!(
            (r.status, r.body["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("not_author"))
        );
    }
    // Message d'une autre conversation de A.
    let r = core
        .call("DELETE", &msg_path(other, &m["id"]), a, None)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = core
        .call(
            "PATCH",
            &msg_path(other, &m["id"]),
            a,
            Some(json!({ "content": "y" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    core.call("DELETE", &path, a, None).await;
    let r = core
        .call("PATCH", &path, a, Some(json!({ "content": "y" })))
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("message_deleted"))
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn block_keeps_reads_and_author_delete_but_refuses_send(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let m = post(&core, a, conv, "x").await.body;
    assert_eq!(
        core.call("PUT", &format!("/blocks/{b}"), a, None)
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    for user in [a, b] {
        assert_eq!(
            core.get(&format!("/conversations/{conv}/messages"), user)
                .await
                .status,
            StatusCode::OK
        );
        assert_eq!(
            core.get(&format!("/conversations/{conv}/changes?after_seq=0"), user)
                .await
                .status,
            StatusCode::OK
        );
        let r = post(&core, user, conv, "non").await;
        assert_eq!(
            (r.status, r.body["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("dm_refused"))
        );
    }
    let r = core
        .call("DELETE", &msg_path(conv, &m["id"]), a, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_block_and_send_never_leave_a_late_message(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let block_path = format!("/blocks/{b}");
    let (sent, blocked) = tokio::join!(
        post(&core, b, conv, "course"),
        core.call("PUT", &block_path, a, None)
    );
    assert_eq!(blocked.status, StatusCode::NO_CONTENT);
    let stored = core.count("SELECT count(*) FROM messages").await;
    match sent.status {
        StatusCode::CREATED => assert_eq!(stored, 1),
        StatusCode::FORBIDDEN => {
            assert_eq!(sent.body["code"].as_str(), Some("dm_refused"));
            assert_eq!(stored, 0);
        }
        other => panic!("statut inattendu {other}"),
    }
    // Après le blocage, plus aucun envoi.
    assert_eq!(
        post(&core, b, conv, "tard").await.status,
        StatusCode::FORBIDDEN
    );
}

/// `n` messages de `author` écrits en SQL, `seq` 1..=n.
async fn seed(core: &Core, conv: Uuid, author: Uuid, n: i64) {
    sqlx::query(
        "INSERT INTO messages (id, conversation_id, seq, last_change_seq, author_id, state, content, idempotency_key) \
         SELECT gen_random_uuid(), $1, g, g, $2, 'sent', 'm' || g, gen_random_uuid() FROM generate_series(1, $3::bigint) g",
    )
    .bind(conv)
    .bind(author)
    .bind(n)
    .execute(&core.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE conversations SET seq = $2 WHERE id = $1")
        .bind(conv)
        .bind(n)
        .execute(&core.pool)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn history_pages_by_seq_desc_without_overlap(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    seed(&core, conv, a, 120).await;
    let p1 = core
        .get(&format!("/conversations/{conv}/messages?limit=50"), b)
        .await;
    assert_eq!(p1.status, StatusCode::OK);
    assert_eq!(p1.body["seq"], json!(120));
    let seqs = |r: &Reply| -> Vec<i64> {
        r.body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["seq"].as_i64().unwrap())
            .collect()
    };
    assert_eq!(seqs(&p1), (71..=120).rev().collect::<Vec<_>>());
    let p2 = core
        .get(
            &format!("/conversations/{conv}/messages?limit=50&before_seq=71"),
            b,
        )
        .await;
    assert_eq!(seqs(&p2), (21..=70).rev().collect::<Vec<_>>());
    let p3 = core
        .get(&format!("/conversations/{conv}/messages?before_seq=21"), b)
        .await;
    assert_eq!(seqs(&p3), (1..=20).rev().collect::<Vec<_>>());
    let default = core
        .get(&format!("/conversations/{conv}/messages"), b)
        .await;
    assert_eq!(seqs(&default).len(), 50);
    for q in ["limit=101", "limit=0", "limit=abc", "before_seq=x"] {
        let r = core
            .get(&format!("/conversations/{conv}/messages?{q}"), b)
            .await;
        assert_eq!(
            (r.status, r.body["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
            "{q}"
        );
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn changes_returns_missed_messages_and_validates(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    // Personne n'écoute `delivery.*` : le rattrapage rend tout de même le message.
    let m1 = post(&core, a, conv, "un").await.body;
    post(&core, a, conv, "deux").await;
    let r = core
        .get(&format!("/conversations/{conv}/changes?after_seq=1"), b)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        (r.body["seq"].clone(), r.body["reset"].clone()),
        (json!(2), json!(false))
    );
    assert_eq!(r.body["messages"].as_array().unwrap().len(), 1);
    assert_eq!(r.body["messages"][0]["content"], json!("deux"));
    // Une édition du message 1 le fait revenir.
    core.call(
        "PATCH",
        &msg_path(conv, &m1["id"]),
        a,
        Some(json!({ "content": "un bis" })),
    )
    .await;
    let r = core
        .get(&format!("/conversations/{conv}/changes?after_seq=2"), b)
        .await;
    assert_eq!(r.body["seq"], json!(3));
    assert_eq!(r.body["messages"][0]["content"], json!("un bis"));
    let r = core
        .get(&format!("/conversations/{conv}/changes?after_seq=3"), b)
        .await;
    assert_eq!(r.body["messages"], json!([]));
    for q in ["", "?after_seq=x", "?after_seq=-1"] {
        let r = core
            .get(&format!("/conversations/{conv}/changes{q}"), b)
            .await;
        assert_eq!(
            (r.status, r.body["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
            "{q}"
        );
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_send_during_changes_shows_up_next_time(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let path = format!("/conversations/{conv}/changes?after_seq=0");
    let (sent, first) = tokio::join!(post(&core, a, conv, "x"), core.get(&path, b));
    assert_eq!(sent.status, StatusCode::CREATED);
    // Instantané : le `seq` rendu et les messages sont de la même vue.
    let n = first.body["messages"].as_array().unwrap().len() as i64;
    assert_eq!(first.body["seq"].as_i64().unwrap(), n);
    let next = core.get(&path, b).await;
    assert_eq!(next.body["messages"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn changes_resets_after_500_changed_messages(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    seed(&core, conv, a, 501).await;
    let r = core
        .get(&format!("/conversations/{conv}/changes?after_seq=0"), b)
        .await;
    assert_eq!(
        (r.body["reset"].clone(), r.body["seq"].clone()),
        (json!(true), json!(501))
    );
    assert_eq!(r.body["messages"], json!([]));
    let r = core
        .get(&format!("/conversations/{conv}/changes?after_seq=1"), b)
        .await;
    assert_eq!(r.body["reset"], json!(false));
    assert_eq!(r.body["messages"].as_array().unwrap().len(), 500);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn conversation_list_shows_peer_and_last_message(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let r = core.get("/conversations", a).await;
    assert_eq!(r.body["conversations"][0]["last_message"], Value::Null);
    post(&core, a, conv, "un").await;
    let last = post(&core, b, conv, "deux").await.body;
    let r = core.get("/conversations", a).await;
    let c = &r.body["conversations"][0];
    assert_eq!(c["conversation_id"], json!(conv));
    assert_eq!(c["kind"], json!("dm"));
    assert_eq!(c["seq"], json!(2));
    assert_eq!(c["peer"]["user_id"], json!(b));
    assert_eq!(c["peer"]["username"], json!("bob"));
    assert_eq!(c["last_message"], last);
    assert_eq!(c["read_markers"], json!([]));
    let carol = core.user("carol").await;
    assert_eq!(
        core.get("/conversations", carol).await.body["conversations"],
        json!([])
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn clock_serves_rfc3339_milliseconds_and_needs_a_token(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let r = core.get("/clock", a).await;
    assert_eq!(r.status, StatusCode::OK);
    let now = r.body["now"].as_str().unwrap();
    assert_eq!(now.len(), 24, "{now}");
    assert!(now.ends_with('Z') && now.as_bytes()[19] == b'.', "{now}");
    let r = core
        .send(Request::get("/clock").body(Body::empty()).unwrap())
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn latency_samples_keep_only_valid_recipient_samples(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let c = core.user("carol").await;
    let m = post(&core, a, conv, "x").await.body["id"].clone();
    let sample = |id: &Value, ms: i64| json!({ "message_id": id, "latency_ms": ms });
    let unknown = json!(Uuid::now_v7());
    let batch = |s: Vec<Value>| Some(json!({ "samples": s }));
    let r = core
        .call("POST", "/latency-samples", a, batch(vec![sample(&m, 10)]))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = core
        .call("POST", "/latency-samples", c, batch(vec![sample(&m, 10)]))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = core
        .call(
            "POST",
            "/latency-samples",
            b,
            batch(vec![
                sample(&m, 70_000),
                sample(&m, -1),
                sample(&unknown, 5),
                sample(&m, 123),
            ]),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let rows: Vec<(Uuid, i32)> =
        sqlx::query_as("SELECT recipient_id, latency_ms FROM latency_samples")
            .fetch_all(&core.pool)
            .await
            .unwrap();
    assert_eq!(rows, vec![(b, 123)]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn latency_batches_are_bounded_and_rate_limited(pool: PgPool) {
    let core = Core::new(pool).await;
    let (_a, b, conv) = dm(&core).await;
    let _ = conv;
    let s = json!({ "message_id": Uuid::now_v7(), "latency_ms": 1 });
    let r = core
        .call(
            "POST",
            "/latency-samples",
            b,
            Some(json!({ "samples": vec![s.clone(); 51] })),
        )
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
    );
    // Le 422 n'a pas dépensé le quota.
    let ok = core
        .call(
            "POST",
            "/latency-samples",
            b,
            Some(json!({ "samples": vec![s.clone(); 50] })),
        )
        .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT);
    let response = core
        .app
        .clone()
        .oneshot(raw(
            b,
            "POST",
            "/latency-samples",
            None,
            Some(json!({ "samples": [s] })),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(response.headers().contains_key(header::RETRY_AFTER));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn purge_deletes_samples_older_than_retention(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm(&core).await;
    let m = post(&core, a, conv, "x").await.body["id"].clone();
    for _ in 0..2 {
        sqlx::query(
            "INSERT INTO latency_samples (message_id, recipient_id, latency_ms) VALUES ($1, $2, 5)",
        )
        .bind(m.as_str().unwrap().parse::<Uuid>().unwrap())
        .bind(b)
        .execute(&core.pool)
        .await
        .unwrap();
    }
    sqlx::query("UPDATE latency_samples SET recorded_at = now() - interval '31 days' WHERE id = (SELECT min(id) FROM latency_samples)")
        .execute(&core.pool)
        .await
        .unwrap();
    let deleted = probe::purge_once(&core.pool, Duration::from_secs(30 * 24 * 3600))
        .await
        .unwrap();
    assert_eq!(deleted, 1);
    assert_eq!(core.count("SELECT count(*) FROM latency_samples").await, 1);
}
