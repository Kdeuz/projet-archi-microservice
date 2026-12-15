//! Tests d'intégration de `core` : membres, présence et propriétaire d'un serveur
//! (E04-REQ-41, E04-REQ-45 à E04-REQ-55, E01-REQ-31, E01-REQ-33, E01-REQ-45).

mod support;

use std::time::Duration;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

fn problem(r: &Reply) -> (StatusCode, Option<&str>) {
    (r.status, r.body["code"].as_str())
}

fn types(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .map(|f| f["type"].as_str().unwrap().to_owned())
        .collect()
}

async fn transfer(core: &Core, space: Uuid, actor: Uuid, body: Value) -> Reply {
    core.call("PUT", &format!("/servers/{space}/owner"), actor, Some(body))
        .await
}

async fn owner_of(core: &Core, space: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT owner_id FROM servers WHERE space_id = $1")
        .bind(space)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn owner_rows(core: &Core) -> i64 {
    core.count("SELECT count(*) FROM audit_log WHERE action = 'owner.transferred'")
        .await
}

async fn nickname(core: &Core, actor: Uuid, space: Uuid, target: Uuid) -> Reply {
    core.call(
        "PUT",
        &format!("/spaces/{space}/members/{target}/nickname"),
        actor,
        Some(json!({ "nickname": "Surnom" })),
    )
    .await
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_list_names_the_owner_and_stays_null_without_gateway(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = core.get(&format!("/spaces/{}/members", t.space), t.b).await;
    assert_eq!(r.status, StatusCode::OK);
    let list = r.body["members"].as_array().unwrap();
    assert_eq!(list.len(), 3);
    for m in list {
        assert_eq!(m["is_owner"], json!(m["user_id"] == json!(t.a)));
        assert_eq!(m["presence"], Value::Null);
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_thousand_members_come_in_one_response(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    sqlx::query(
        "INSERT INTO members (space_id, user_id) SELECT $1, gen_random_uuid() FROM generate_series(1, 997)",
    )
    .bind(t.space)
    .execute(&core.pool)
    .await
    .unwrap();
    let r = core.get(&format!("/spaces/{}/members", t.space), t.b).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["members"].as_array().unwrap().len(), 1000);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn server_co_members_get_presence_once_and_stop_after_leaving(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    let c = core.user("carol").await;
    core.make_friends(a, b, "bob").await;
    core.make_friends(a, c, "carol").await;
    let r = core
        .call("POST", "/servers", a, Some(json!({ "name": "Club" })))
        .await;
    let space: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
    for u in [b, c] {
        let r = core
            .call(
                "POST",
                &format!("/spaces/{space}/members"),
                a,
                Some(json!({ "user_id": u })),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED);
    }
    // B et C partagent aussi un groupe, sans être amis.
    let r = core
        .call("POST", "/groups", a, Some(json!({ "member_ids": [b, c] })))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let group: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
    let mut frames = core.frames(&[a, b, c]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    core.presence_changed(c, "offline").await;
    let expected =
        json!({ "type": "presence.updated", "data": { "user_id": c, "status": "offline" } });
    assert_eq!(frames.drain(b).await, std::slice::from_ref(&expected));
    assert_eq!(frames.drain(a).await, [expected]);
    frames.none(c).await;
    // Ancien co-membre : B quitte le serveur et le groupe.
    let r = core
        .call("DELETE", &format!("/spaces/{space}/members/me"), b, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = core
        .call("DELETE", &format!("/spaces/{group}/members/me"), b, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    frames.drain(a).await;
    frames.drain(b).await;
    frames.drain(c).await;
    core.presence_changed(c, "away").await;
    frames.none(b).await;
    assert_eq!(frames.drain(a).await.len(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn nicknames_follow_the_owner_rule(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = nickname(&core, t.b, t.space, t.b).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    for u in [t.a, t.b, t.c] {
        assert_eq!(types(&frames.drain(u).await), ["member.updated"]);
    }
    let r = nickname(&core, t.a, t.space, t.c).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    for u in [t.a, t.b, t.c] {
        assert_eq!(types(&frames.drain(u).await), ["member.updated"]);
    }
    let r = nickname(&core, t.b, t.space, t.c).await;
    assert_eq!(
        problem(&r),
        (StatusCode::FORBIDDEN, Some("permission_denied"))
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn leaving_keeps_messages_ignores_the_successor_and_closes_access(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = core.say(t.c, t.conv, "bonjour").await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/me?successor_id={}", t.space, t.b),
            t.c,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(types(&frames.drain(t.a).await), ["member.left"]);
    assert_eq!(types(&frames.drain(t.b).await), ["member.left"]);
    assert_eq!(types(&frames.drain(t.c).await), ["space.removed"]);
    assert_eq!(
        core.count("SELECT count(*) FROM messages WHERE content = 'bonjour'")
            .await,
        1
    );
    assert_eq!(owner_of(&core, t.space).await, t.a);
    let r = core
        .get(&format!("/conversations/{}/messages", t.conv), t.c)
        .await;
    assert_eq!(problem(&r), (StatusCode::NOT_FOUND, Some("not_found")));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_owner_stays_when_trying_to_leave(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/me", t.space),
            t.a,
            None,
        )
        .await;
    assert_eq!(
        problem(&r),
        (StatusCode::CONFLICT, Some("owner_cannot_leave"))
    );
    let still: i64 =
        sqlx::query_scalar("SELECT count(*) FROM members WHERE space_id = $1 AND user_id = $2")
            .bind(t.space)
            .bind(t.a)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!(still, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_link_outlives_its_creator_membership(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let d = core.user("dave").await;
    let path = format!("/servers/{}/invites", t.space);
    let code = core.call("POST", &path, t.c, None).await.body["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let other = core.call("POST", &path, t.c, None).await.body["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/me", t.space),
            t.c,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = core
        .call("POST", &format!("/invites/{code}/accept"), d, None)
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{}/invites/{other}", t.space),
            t.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_owner_excludes_but_not_oneself(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/{}", t.space, t.a),
            t.a,
            None,
        )
        .await;
    assert_eq!(
        problem(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
    );
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/{}", t.space, t.c),
            t.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_owner_transfers_and_it_is_audited(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = transfer(&core, t.space, t.a, json!({ "user_id": t.b })).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(owner_of(&core, t.space).await, t.b);
    for u in [t.a, t.b, t.c] {
        assert_eq!(types(&frames.drain(u).await), ["space.updated"]);
    }
    assert_eq!(owner_rows(&core).await, 1);
    let target: Uuid = sqlx::query_scalar(
        "SELECT target_user_id FROM audit_log WHERE action = 'owner.transferred'",
    )
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!(target, t.b);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn failed_transfers_change_nothing(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    // Vers soi : 200, ni audit ni trame.
    let r = transfer(&core, t.space, t.a, json!({ "user_id": t.a })).await;
    assert_eq!(r.status, StatusCode::OK);
    // Vers un non-membre : 404.
    let r = transfer(&core, t.space, t.a, json!({ "user_id": t.t })).await;
    assert_eq!(problem(&r), (StatusCode::NOT_FOUND, Some("not_found")));
    // Réservé au propriétaire : 403.
    let r = transfer(&core, t.space, t.b, json!({ "user_id": t.c })).await;
    assert_eq!(
        problem(&r),
        (StatusCode::FORBIDDEN, Some("permission_denied"))
    );
    // Corps illisible : 422.
    let r = transfer(&core, t.space, t.a, json!({ "nope": 1 })).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    // Non-membre : 404 avant toute autre règle.
    let r = transfer(&core, t.space, t.t, json!({ "user_id": t.t })).await;
    assert_eq!(problem(&r), (StatusCode::NOT_FOUND, Some("not_found")));
    assert_eq!(owner_of(&core, t.space).await, t.a);
    assert_eq!(owner_rows(&core).await, 0);
    for u in [t.a, t.b, t.c] {
        frames.none(u).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn transfer_and_leave_race_keeps_one_member_owner(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    core.make_friends(a, b, "bob").await;
    for round in 0..50 {
        let r = core
            .call("POST", "/servers", a, Some(json!({ "name": "Course" })))
            .await;
        let space: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
        let r = core
            .call(
                "POST",
                &format!("/spaces/{space}/members"),
                a,
                Some(json!({ "user_id": b })),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "round {round}");
        let leave = format!("/spaces/{space}/members/me");
        let (moved, left) = tokio::join!(
            transfer(&core, space, a, json!({ "user_id": b })),
            core.call("DELETE", &leave, b, None),
        );
        let owner = owner_of(&core, space).await;
        let owner_is_member: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM members WHERE space_id = $1 AND user_id = $2)",
        )
        .bind(space)
        .bind(owner)
        .fetch_one(&core.pool)
        .await
        .unwrap();
        assert!(owner_is_member, "round {round}");
        match (moved.status, left.status) {
            (StatusCode::OK, StatusCode::CONFLICT) => assert_eq!(owner, b, "round {round}"),
            (StatusCode::NOT_FOUND, StatusCode::NO_CONTENT) => {
                assert_eq!(owner, a, "round {round}")
            }
            other => panic!("round {round}: {other:?}"),
        }
    }
}
