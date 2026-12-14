//! Tests d'intégration de `core` : compte supprimé et serveurs (story 4.5). Harnais dans `support`.

mod support;

use std::time::Duration;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

fn kinds(frames: &[Value]) -> Vec<&str> {
    frames.iter().map(|f| f["type"].as_str().unwrap()).collect()
}

async fn owner_of(core: &Core, space: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT owner_id FROM servers WHERE space_id = $1")
        .bind(space)
        .fetch_optional(&core.pool)
        .await
        .unwrap()
}

async fn members_of(core: &Core, space: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT user_id FROM members WHERE space_id = $1")
        .bind(space)
        .fetch_all(&core.pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_deleted_member_leaves_the_server_and_the_others_are_told(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    assert!(core.delete_account(t.b).await);
    assert!(!members_of(&core, t.space).await.contains(&t.b));
    assert_eq!(owner_of(&core, t.space).await, Some(t.a));
    for u in [t.a, t.c] {
        assert_eq!(kinds(&frames.drain(u).await), ["member.left"]);
    }
    frames.none(t.b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_deleted_owner_gives_the_server_to_the_oldest_then_smallest_id(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    sqlx::query("UPDATE members SET joined_at = '2026-01-01T00:00:00Z' WHERE space_id = $1 AND user_id = $2")
        .bind(t.space)
        .bind(t.a)
        .execute(&core.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE members SET joined_at = '2026-02-01T00:00:00Z' WHERE space_id = $1 AND user_id <> $2")
        .bind(t.space)
        .bind(t.a)
        .execute(&core.pool)
        .await
        .unwrap();
    let audit_before = core.count("SELECT count(*) FROM audit_log").await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    assert!(core.delete_account(t.a).await);
    assert_eq!(owner_of(&core, t.space).await, Some(t.b.min(t.c)));
    for u in [t.b, t.c] {
        assert_eq!(
            kinds(&frames.drain(u).await),
            ["member.left", "space.updated"]
        );
    }
    frames.none(t.a).await;
    assert_eq!(
        core.count("SELECT count(*) FROM audit_log").await,
        audit_before
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_sole_member_deleted_removes_the_server_and_releases_both_images(pool: PgPool) {
    let core = Core::new(pool).await;
    let d = core.user("dave").await;
    let r = core
        .call("POST", "/servers", d, Some(json!({ "name": "Seul" })))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let space: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
    let (icon, back) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query("UPDATE spaces SET icon_file_id = $2, background_file_id = $3 WHERE id = $1")
        .bind(space)
        .bind(icon)
        .bind(back)
        .execute(&core.pool)
        .await
        .unwrap();
    assert!(core.delete_account(d).await);
    assert_eq!(core.count("SELECT count(*) FROM spaces").await, 0);
    assert_eq!(core.count("SELECT count(*) FROM servers").await, 0);
    let released: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'core.file.released'",
    )
    .fetch_all(&core.pool)
    .await
    .unwrap();
    assert_eq!(released.len(), 2);
    let ids: Vec<&Value> = released.iter().map(|p| &p["file_id"]).collect();
    assert!(ids.contains(&&json!(icon)) && ids.contains(&&json!(back)));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_link_of_the_deleted_account_loses_its_creator_and_still_works(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let e = core.user("eve").await;
    let r = core
        .call("POST", &format!("/servers/{}/invites", t.space), t.a, None)
        .await;
    let code = r.body["code"].as_str().unwrap().to_owned();
    assert!(core.delete_account(t.a).await);
    let creator: Option<Uuid> =
        sqlx::query_scalar("SELECT creator_id FROM invites WHERE code = $1")
            .bind(&code)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!(creator, None);
    let r = core
        .call("POST", &format!("/invites/{code}/accept"), e, None)
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn channel_messages_stay_without_author(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    assert_eq!(
        core.say(t.a, t.conv, "salon").await.status,
        StatusCode::CREATED
    );
    assert!(core.delete_account(t.a).await);
    let row: (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(author_id) FROM messages WHERE conversation_id = $1",
    )
    .bind(t.conv)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!(row, (1, 0));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_transfer_then_the_deletion_leave_no_identifier_in_the_audit_log(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = core
        .call(
            "PUT",
            &format!("/servers/{}/owner", t.space),
            t.a,
            Some(json!({ "user_id": t.b })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert!(core.delete_account(t.a).await);
    let left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE actor_id = $1 OR target_user_id = $1 \
            OR details::text LIKE '%' || $1::text || '%'",
    )
    .bind(t.a)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
    assert_eq!(owner_of(&core, t.space).await, Some(t.b));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_replayed_deletion_changes_and_delivers_nothing(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let e = Core::event("identity.user.deleted", json!({ "user_id": t.a }));
    assert!(core.process(&e).await);
    let owner = owner_of(&core, t.space).await;
    let members = members_of(&core, t.space).await.len();
    let mut frames = core.frames(&[t.b, t.c]).await;
    assert!(!core.process(&e).await);
    assert_eq!(owner_of(&core, t.space).await, owner);
    assert_eq!(members_of(&core, t.space).await.len(), members);
    frames.none(t.b).await;
    frames.none(t.c).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deletion_and_concurrent_sends_across_servers_do_not_deadlock(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let mut convs = vec![(t.space, t.conv)];
    for i in 0..3 {
        let r = core
            .call(
                "POST",
                "/servers",
                t.a,
                Some(json!({ "name": format!("S{i}") })),
            )
            .await;
        let space: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
        let r = core
            .call(
                "POST",
                &format!("/spaces/{space}/members"),
                t.a,
                Some(json!({ "user_id": t.b })),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
        let r = core.get(&format!("/servers/{space}/channels"), t.a).await;
        let conv: Uuid = r.body["channels"][0]["conversation_id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        convs.push((space, conv));
    }
    let sends = async {
        for _ in 0..3 {
            for (_, conv) in &convs {
                core.say(t.a, *conv, "course").await;
            }
        }
    };
    let both = tokio::time::timeout(Duration::from_secs(30), async {
        tokio::join!(sends, core.delete_account(t.a))
    })
    .await
    .expect("interblocage");
    assert!(both.1);
    let authored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM messages WHERE content = 'course' AND author_id IS NOT NULL",
    )
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!(authored, 0);
    for (space, _) in &convs {
        assert_eq!(owner_of(&core, *space).await, Some(t.b));
    }
}
