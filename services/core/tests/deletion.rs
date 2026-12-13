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
