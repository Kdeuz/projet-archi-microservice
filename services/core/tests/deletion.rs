//! Tests d'intégration de `core` : anonymisation d'un compte supprimé (story 2.4). Harnais dans `support`.

mod support;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

/// Lignes qui portent encore l'identifiant, toutes colonnes confondues, hors `profile_copies`.
async fn leftovers(core: &Core, user: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM friendships WHERE $1 IN (user_low, user_high, requester_id)) \
              + (SELECT count(*) FROM blocks WHERE $1 IN (blocker_id, blocked_id)) \
              + (SELECT count(*) FROM read_markers WHERE user_id = $1) \
              + (SELECT count(*) FROM latency_samples WHERE recipient_id = $1) \
              + (SELECT count(*) FROM messages WHERE author_id = $1) \
              + (SELECT count(*) FROM dm_pairs WHERE $1 IN (user_low, user_high)) \
              + (SELECT count(*) FROM outbox_events WHERE payload::text LIKE '%' || $1::text || '%')",
    )
    .bind(user)
    .fetch_one(&core.pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn messages_stay_readable_without_author_and_dm_survives(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, a, b) = core.open_dm("alice", "bob").await;
    core.say(a, conv, "un").await;
    core.say(b, conv, "deux").await;
    core.say(a, conv, "trois").await;
    assert!(core.delete_account(a).await);

    for path in [
        format!("/conversations/{conv}/messages"),
        format!("/conversations/{conv}/changes?after_seq=0"),
    ] {
        let r = core.get(&path, b).await;
        assert_eq!(r.status, StatusCode::OK);
        let msgs = r.body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3, "{path}");
        let mut by_content: Vec<(String, Value)> = msgs
            .iter()
            .map(|m| {
                (
                    m["content"].as_str().unwrap().to_owned(),
                    m["author_id"].clone(),
                )
            })
            .collect();
        by_content.sort_by(|x, y| x.0.cmp(&y.0));
        assert_eq!(
            by_content,
            vec![
                ("deux".to_owned(), json!(b)),
                ("trois".to_owned(), Value::Null),
                ("un".to_owned(), Value::Null),
            ]
        );
    }
    let list = core.get("/conversations", b).await;
    let conversations = list.body["conversations"].as_array().unwrap();
    assert_eq!(conversations.len(), 1);
    assert_eq!(conversations[0]["conversation_id"], json!(conv));
    assert_eq!(conversations[0]["peer"]["user_id"], Value::Null);
    assert_eq!(conversations[0]["peer"]["username"], Value::Null);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn every_relation_and_profile_trace_of_the_account_is_erased(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, a, b) = core.open_dm("alice", "bob").await;
    let c = core.user("carol").await;
    let d = core.user("dave").await;
    core.make_friends(a, c, "carol").await;
    // Demande en attente et blocages posé et reçu.
    assert_eq!(
        core.befriend_request(d, "alice").await.status,
        StatusCode::CREATED
    );
    let e = core.user("erin").await;
    assert_eq!(
        core.call("PUT", &format!("/blocks/{e}"), a, None)
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    let f = core.user("frank").await;
    assert_eq!(
        core.call("PUT", &format!("/blocks/{a}"), f, None)
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    let m = core.say(b, conv, "salut").await;
    sqlx::query(
        "INSERT INTO read_markers (conversation_id, user_id, last_read_seq) VALUES ($1, $2, 1)",
    )
    .bind(conv)
    .bind(a)
    .execute(&core.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO latency_samples (message_id, recipient_id, latency_ms) VALUES ($1, $2, 10)",
    )
    .bind(m.body["id"].as_str().unwrap().parse::<Uuid>().unwrap())
    .bind(a)
    .execute(&core.pool)
    .await
    .unwrap();
    core.feed(a, "alice2", Some(Uuid::now_v7()), "2026-12-10T10:00:00Z")
        .await;
    assert!(leftovers(&core, a).await > 0);

    assert!(core.delete_account(a).await);
    assert_eq!(leftovers(&core, a).await, 0);
    let (username, avatar, deleted): (Option<String>, Option<Uuid>, bool) = sqlx::query_as(
        "SELECT username, avatar_file_id, deleted_at IS NOT NULL FROM profile_copies WHERE user_id = $1",
    )
    .bind(a)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!((username, avatar, deleted), (None, None, true));
    // Seule trace : la pierre tombale.
    assert_eq!(
        core.count(
            "SELECT count(*) FROM profile_copies WHERE username IS NULL AND deleted_at IS NOT NULL"
        )
        .await,
        1
    );
    for user in [b, c] {
        let r = core.get("/friends", user).await;
        assert!(!r.body.to_string().contains(&a.to_string()), "{:?}", r.body);
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn late_writes_and_late_profile_are_refused_and_replay_is_a_noop(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, a, b) = core.open_dm("alice", "bob").await;
    let event = Core::event("identity.user.deleted", json!({ "user_id": a }));
    assert!(core.process(&event).await);
    assert!(!core.process(&event).await);
    // Deuxième événement pour le même compte : aucun effet, aucune erreur.
    assert!(core.delete_account(a).await);

    let r = core.say(a, conv, "tard").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );
    let r = core
        .call("POST", "/dms", a, Some(json!({ "user_id": b })))
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("dm_refused"))
    );
    let r = core.befriend_request(a, "bob").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("dm_refused"))
    );
    let r = core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("dm_refused"))
    );

    assert!(
        core.feed(a, "alice", Some(Uuid::now_v7()), "2030-01-01T00:00:00Z")
            .await
    );
    let (username, avatar): (Option<String>, Option<Uuid>) =
        sqlx::query_as("SELECT username, avatar_file_id FROM profile_copies WHERE user_id = $1")
            .bind(a)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!((username, avatar), (None, None));
    assert_eq!(leftovers(&core, a).await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_send_leaves_no_message_with_the_deleted_author(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, a, _b) = core.open_dm("alice", "bob").await;
    for round in 0..5 {
        let sends = async {
            let mut statuses = vec![];
            for i in 0..5 {
                statuses.push(core.say(a, conv, &format!("m{round}-{i}")).await.status);
            }
            statuses
        };
        let (statuses, _) = tokio::join!(sends, async {
            if round == 2 {
                assert!(core.delete_account(a).await);
            }
        });
        for s in statuses {
            assert!(
                [
                    StatusCode::CREATED,
                    StatusCode::FORBIDDEN,
                    StatusCode::NOT_FOUND
                ]
                .contains(&s),
                "{s}"
            );
        }
    }
    assert_eq!(leftovers(&core, a).await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deletion_delivers_no_frame(pool: PgPool) {
    let core = Core::new(pool).await;
    let (_conv, a, b) = core.open_dm("alice", "bob").await;
    let c = core.user("carol").await;
    let mut frames = core.frames(&[a, b, c]).await;
    assert!(core.delete_account(a).await);
    frames.none(b).await;
    frames.none(c).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn writers_targeting_the_account_wait_for_the_deletion(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    let d = core.user("dora").await;
    core.make_friends(b, a, "alice").await;
    // Suppression en cours, non validée : les écrivains ciblant A doivent attendre.
    let mut tx = core.pool.begin().await.unwrap();
    let envelope = Core::event("identity.user.deleted", json!({ "user_id": a }));
    core_service::deletion::anonymize(&mut tx, &envelope)
        .await
        .unwrap();
    // Les trois écrivains partent ensemble, avant le commit : chacun doit attendre le verrou.
    let block_path = format!("/blocks/{a}");
    let writers = async {
        tokio::join!(
            core.call("PUT", &block_path, b, None),
            core.befriend_request(d, "alice"),
            core.call("POST", "/dms", b, Some(json!({ "user_id": a }))),
        )
    };
    let commit = async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        tx.commit().await.unwrap();
    };
    let ((block, request, dm), ()) = tokio::join!(writers, commit);
    assert_eq!(block.status, StatusCode::NOT_FOUND);
    assert_eq!(request.status, StatusCode::NOT_FOUND);
    assert_eq!(dm.status, StatusCode::FORBIDDEN);
    assert_eq!(dm.body["code"], "dm_refused");
    assert_eq!(leftovers(&core, a).await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn latency_sample_of_the_account_waits_for_the_deletion(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, a, b) = core.open_dm("alice", "bob").await;
    let m = core.say(b, conv, "from-bob").await;
    let message_id = m.body["id"].clone();
    let mut tx = core.pool.begin().await.unwrap();
    let envelope = Core::event("identity.user.deleted", json!({ "user_id": a }));
    core_service::deletion::anonymize(&mut tx, &envelope)
        .await
        .unwrap();
    let post = core.call(
        "POST",
        "/latency-samples",
        a,
        Some(json!({ "samples": [{ "message_id": message_id, "latency_ms": 10 }] })),
    );
    let commit = async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        tx.commit().await.unwrap();
    };
    let (reply, ()) = tokio::join!(post, commit);
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(leftovers(&core, a).await, 0);
}

fn kinds(frames: &[Value]) -> Vec<&str> {
    frames.iter().map(|f| f["type"].as_str().unwrap()).collect()
}

async fn admin_of(core: &Core, space: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT admin_id FROM groups WHERE space_id = $1")
        .bind(space)
        .fetch_optional(&core.pool)
        .await
        .unwrap()
}

async fn audit_leftovers(core: &Core, user: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE actor_id = $1 OR target_user_id = $1 \
            OR details::text LIKE '%' || $1::text || '%'",
    )
    .bind(user)
    .fetch_one(&core.pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn account_leaves_every_group_with_succession_and_frames_after_member_left(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    // F : A simple membre, B admin.
    let r = core
        .call("POST", "/groups", t.b, Some(json!({ "member_ids": [t.a] })))
        .await;
    let f: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
    sqlx::query(
        "UPDATE members SET joined_at = joined_at - interval '1 day' WHERE space_id = $1 AND user_id = $2",
    )
    .bind(t.space)
    .bind(t.b)
    .execute(&core.pool)
    .await
    .unwrap();
    let before: i64 = core.count("SELECT count(*) FROM audit_log").await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    assert!(core.delete_account(t.a).await);

    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM members WHERE user_id = $1")
            .bind(t.a)
            .fetch_one(&core.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(admin_of(&core, t.space).await, Some(t.b));
    assert_eq!(admin_of(&core, f).await, Some(t.b));
    let fb = frames.drain(t.b).await;
    // Dans G : member.left puis space.updated ; dans F : member.left seul.
    let g_frames: Vec<&Value> = fb
        .iter()
        .filter(|x| {
            x["data"]["space_id"] == json!(t.space)
                || x["data"]["space"]["space_id"] == json!(t.space)
        })
        .collect();
    assert_eq!(g_frames.len(), 2, "{fb:?}");
    assert_eq!(g_frames[0]["type"], json!("member.left"));
    assert_eq!(g_frames[1]["type"], json!("space.updated"));
    assert_eq!(
        g_frames[1]["data"]["space"]["group"]["admin_id"],
        json!(t.b)
    );
    assert_eq!(
        kinds(&fb).iter().filter(|k| **k == "member.left").count(),
        2
    );
    assert_eq!(
        kinds(&frames.drain(t.c).await),
        ["member.left", "space.updated"]
    );
    assert_eq!(core.count("SELECT count(*) FROM audit_log").await, before);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn last_member_deleting_removes_the_group_and_releases_images(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    core.make_friends(a, b, "bob").await;
    let r = core
        .call("POST", "/groups", a, Some(json!({ "member_ids": [b] })))
        .await;
    let space: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
    let conv: Uuid = r.body["conversation_id"].as_str().unwrap().parse().unwrap();
    let left = core
        .call("DELETE", &format!("/spaces/{space}/members/me"), b, None)
        .await;
    assert_eq!(left.status, StatusCode::NO_CONTENT);
    core.say(a, conv, "seul").await;
    let icon = Uuid::now_v7();
    sqlx::query("UPDATE spaces SET icon_file_id = $2 WHERE id = $1")
        .bind(space)
        .bind(icon)
        .execute(&core.pool)
        .await
        .unwrap();
    let mut frames = core.frames(&[a]).await;
    assert!(core.delete_account(a).await);
    assert_eq!(core.count("SELECT count(*) FROM spaces").await, 0);
    assert_eq!(core.count("SELECT count(*) FROM messages").await, 0);
    let released: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'core.file.released'",
    )
    .fetch_all(&core.pool)
    .await
    .unwrap();
    assert_eq!(released.len(), 1);
    assert_eq!(released[0]["file_id"], json!(icon));
    frames.none(a).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn audit_log_carries_one_pseudonym_and_group_messages_lose_their_author(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let d = core.user("dave").await;
    core.make_friends(t.a, d, "dave").await;
    core.call(
        "POST",
        &format!("/spaces/{}/members", t.space),
        t.a,
        Some(json!({ "user_id": d })),
    )
    .await;
    let m = core.say(t.b, t.conv, "a retirer").await;
    let id = m.body["id"].as_str().unwrap().to_owned();
    let r = core
        .call(
            "POST",
            &format!("/conversations/{}/messages/{id}/removal", t.conv),
            t.a,
            None,
        )
        .await;
    assert!(r.status.is_success(), "{:?}", r.body);
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/{d}", t.space),
            t.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    core.say(t.a, t.conv, "message de A").await;
    let rows: i64 = core.count("SELECT count(*) FROM audit_log").await;
    assert_eq!(rows, 2);
    assert!(core.delete_account(t.a).await);

    assert_eq!(audit_leftovers(&core, t.a).await, 0);
    let actors: Vec<Uuid> = sqlx::query_scalar("SELECT actor_id FROM audit_log")
        .fetch_all(&core.pool)
        .await
        .unwrap();
    assert_eq!(actors.len(), 2);
    assert_eq!(actors[0], actors[1]);
    assert_ne!(actors[0], t.a);
    let target: Option<Uuid> =
        sqlx::query_scalar("SELECT target_user_id FROM audit_log WHERE action = 'member.excluded'")
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!(target, Some(d));
    assert_ne!(target, Some(t.a));
    // Le pseudonyme est écrit à la place de l'identifiant d'acteur ; la cible d'une exclusion
    // reste D (pas A).
    let pseudonym = actors[0];
    assert_eq!(
        core.count("SELECT count(*) FROM messages WHERE author_id IS NULL")
            .await,
        1
    );
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables \
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE' AND table_name <> 'audit_log'",
    )
    .fetch_all(&core.pool)
    .await
    .unwrap();
    assert!(!tables.is_empty());
    for table in tables {
        let leaked: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM \"{table}\" WHERE \"{table}\"::text LIKE '%{pseudonym}%'"
        )))
        .fetch_one(&core.pool)
        .await
        .unwrap();
        assert_eq!(leaked, 0, "{table}");
    }
    let r = core
        .get(&format!("/conversations/{}/messages", t.conv), t.b)
        .await;
    let nulls = r.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["author_id"].is_null())
        .count();
    assert_eq!(nulls, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn replayed_group_deletion_changes_and_delivers_nothing(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let event = Core::event("identity.user.deleted", json!({ "user_id": t.a }));
    assert!(core.process(&event.clone()).await);
    let mut frames = core.frames(&[t.b, t.c]).await;
    let dump = |core: &Core| {
        let pool = core.pool.clone();
        async move {
            sqlx::query_scalar::<_, String>(
                "SELECT (SELECT string_agg(user_id::text, ',' ORDER BY user_id) FROM members) \
                     || (SELECT string_agg(admin_id::text, ',') FROM groups) \
                     || (SELECT coalesce(string_agg(actor_id::text, ','), '') FROM audit_log)",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let before = dump(&core).await;
    assert!(!core.process(&event).await);
    assert_eq!(dump(&core).await, before);
    frames.none(t.b).await;
    frames.none(t.c).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deletion_and_send_race_leaves_no_deadlock_and_an_anonymous_message(pool: PgPool) {
    let core = Core::new(pool).await;
    for round in 0..30 {
        let t = trio(&core).await;
        let (sent, deleted) =
            tokio::join!(core.say(t.a, t.conv, "course"), core.delete_account(t.a));
        assert!(deleted, "round {round}");
        assert!(
            matches!(
                sent.status,
                StatusCode::CREATED | StatusCode::NOT_FOUND | StatusCode::FORBIDDEN
            ),
            "round {round}: {:?}",
            sent.status
        );
        let authored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM messages WHERE content = 'course' AND author_id IS NOT NULL",
        )
        .fetch_one(&core.pool)
        .await
        .unwrap();
        assert_eq!(authored, 0, "round {round}");
        sqlx::query("DELETE FROM spaces")
            .execute(&core.pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM profile_copies")
            .execute(&core.pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM friendships")
            .execute(&core.pool)
            .await
            .unwrap();
    }
}

async fn rows(core: &Core, user: Uuid) -> (i64, i64, i64, i64) {
    let q = |sql: &'static str| async move {
        sqlx::query_scalar::<_, i64>(sql)
            .bind(user)
            .fetch_one(&core.pool)
            .await
            .unwrap()
    };
    (
        q("SELECT count(*) FROM bans WHERE user_id = $1").await,
        q("SELECT count(*) FROM alert_reports WHERE reporter_id = $1").await,
        q("SELECT count(*) FROM moderation_alerts WHERE decided_by = $1").await,
        q("SELECT count(*) FROM audit_log WHERE actor_id = $1 OR target_user_id = $1").await,
    )
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleted_account_loses_bans_reports_and_decisions_and_replay_writes_nothing(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let s = k.space;
    let ok = |r: Reply| assert!(r.status.is_success(), "{:?}", r.body);
    ok(core
        .call(
            "PUT",
            &format!("/spaces/{s}/members/{}/permissions", k.b),
            k.a,
            Some(json!({ "permissions": ["manage_messages"] })),
        )
        .await);
    // B signale un message de C ; B décide l'alerte d'un message de A signalé par C.
    let by_c: Uuid = core.say(k.c, k.conv, "de c").await.body["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let by_a: Uuid = core.say(k.a, k.conv, "de a").await.body["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    ok(core
        .call(
            "POST",
            &format!("/conversations/{}/messages/{by_c}/reports", k.conv),
            k.b,
            None,
        )
        .await);
    ok(core
        .call(
            "POST",
            &format!("/conversations/{}/messages/{by_a}/reports", k.conv),
            k.c,
            None,
        )
        .await);
    let alert: Uuid = sqlx::query_scalar("SELECT id FROM moderation_alerts WHERE message_id = $1")
        .bind(by_a)
        .fetch_one(&core.pool)
        .await
        .unwrap();
    ok(core
        .call(
            "POST",
            &format!("/spaces/{s}/alerts/{alert}/reject"),
            k.b,
            None,
        )
        .await);
    // B banni d'un second serveur où il n'est pas membre.
    let r = core
        .call("POST", "/servers", k.a, Some(json!({ "name": "Autre" })))
        .await;
    let other: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
    let r = core
        .call("PUT", &format!("/spaces/{other}/bans/{}", k.t), k.a, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = core
        .call("PUT", &format!("/spaces/{other}/bans/{}", k.b), k.a, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let before = rows(&core, k.b).await;
    assert!(
        before.0 == 1 && before.1 == 1 && before.2 == 1 && before.3 > 0,
        "{before:?}"
    );

    let event = Core::event("identity.user.deleted", json!({ "user_id": k.b }));
    assert!(core.process(&event).await);
    assert_eq!(rows(&core, k.b).await, (0, 0, 0, 0));
    let decider: Option<Uuid> =
        sqlx::query_scalar("SELECT decided_by FROM moderation_alerts WHERE id = $1")
            .bind(alert)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert!(decider.is_none());
    let status: String = sqlx::query_scalar("SELECT status FROM moderation_alerts WHERE id = $1")
        .bind(alert)
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(status, "rejected");
    // Les rôles et droits de B partent avec `members`.
    let own: i64 = sqlx::query_scalar("SELECT count(*) FROM members WHERE user_id = $1")
        .bind(k.b)
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(own, 0);
    // Les lignes d'audit restent, sous pseudonyme ; les bans des autres aussi.
    assert_eq!(core.count("SELECT count(*) FROM bans").await, 1);
    let kept: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_log WHERE space_id = $1 ORDER BY created_at, id",
    )
    .bind(other)
    .fetch_all(&core.pool)
    .await
    .unwrap();
    assert_eq!(kept, ["member.banned", "member.banned"]);

    // Rejeu : même effet nul.
    let snapshot = (
        core.count("SELECT count(*) FROM bans").await,
        core.count("SELECT count(*) FROM alert_reports").await,
        core.count("SELECT count(*) FROM audit_log").await,
        core.count("SELECT count(*) FROM outbox_events").await,
    );
    assert!(!core.process(&event).await);
    assert!(
        core.process(&Core::event(
            "identity.user.deleted",
            json!({ "user_id": k.b }),
        ))
        .await
    );
    assert_eq!(
        snapshot,
        (
            core.count("SELECT count(*) FROM bans").await,
            core.count("SELECT count(*) FROM alert_reports").await,
            core.count("SELECT count(*) FROM audit_log").await,
            core.count("SELECT count(*) FROM outbox_events").await,
        )
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn banning_a_deleted_account_writes_nothing(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    assert!(core.delete_account(k.t).await);
    let audit: i64 = core.count("SELECT count(*) FROM audit_log").await;
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/bans/{}", k.space, k.t),
            k.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.count("SELECT count(*) FROM bans").await, 0);
    assert_eq!(core.count("SELECT count(*) FROM audit_log").await, audit);
}
