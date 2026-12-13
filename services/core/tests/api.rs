//! Tests d'intégration de `core` : amis et blocage. Harnais dans `support`.

mod support;

use std::time::Duration;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

// --- Socle ---------------------------------------------------------------------------------

#[sqlx::test(migrator = "MIGRATOR")]
async fn health_is_open_and_other_routes_need_a_valid_token(pool: PgPool) {
    let core = Core::new(pool).await;
    let r = core
        .send(Request::get("/health").body(Body::empty()).unwrap())
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let user = Uuid::now_v7();
    let cases = [
        None,
        Some(token(7, KID, "messagerie", user, now() - 10)),
        Some(token(9, KID, "messagerie", user, now() + 900)),
        Some(token(7, "inconnue", "messagerie", user, now() + 900)),
        Some(token(7, KID, "autre", user, now() + 900)),
    ];
    for t in cases {
        let mut req = Request::get("/friends");
        if let Some(t) = t {
            req = req.header(header::COOKIE, format!("access_token={t}"));
        }
        let r = core.send(req.body(Body::empty()).unwrap()).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn profile_copy_keeps_the_newest_and_ignores_older_or_equal_replays(pool: PgPool) {
    let core = Core::new(pool).await;
    let user = Uuid::now_v7();
    let avatar = Uuid::now_v7();
    assert!(core.feed(user, "bob", None, "2026-12-09T10:00:00Z").await);
    assert!(
        core.feed(user, "bobby", Some(avatar), "2026-12-09T11:00:00Z")
            .await
    );
    core.feed(user, "old", None, "2026-12-09T09:00:00Z").await;
    core.feed(user, "same", None, "2026-12-09T11:00:00Z").await;
    let row: (Option<String>, Option<Uuid>) =
        sqlx::query_as("SELECT username, avatar_file_id FROM profile_copies WHERE user_id = $1")
            .bind(user)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!(row, (Some("bobby".into()), Some(avatar)));

    sqlx::query("UPDATE profile_copies SET deleted_at = now() WHERE user_id = $1")
        .bind(user)
        .execute(&core.pool)
        .await
        .unwrap();
    core.feed(user, "after", None, "2026-12-09T12:00:00Z").await;
    let name: Option<String> =
        sqlx::query_scalar("SELECT username FROM profile_copies WHERE user_id = $1")
            .bind(user)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!(name.as_deref(), Some("bobby"));
}

// --- Demandes ------------------------------------------------------------------------------

#[sqlx::test(migrator = "MIGRATOR")]
async fn request_then_accept_delivers_friendship_then_presence(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    let mut frames = core.frames(&[a, b]).await;
    core.responder(&[(a, "online"), (b, "dnd")]).await;

    let r = core.befriend_request(a, "bob").await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.body["status"], "requested");
    assert_eq!(r.body["user_id"], json!(b));
    assert_eq!(r.body["username"], "bob");
    let id = r.body["friendship_id"].as_str().unwrap().to_owned();
    assert_eq!(
        friendship(&frames.next(a).await),
        ("friendship.updated".into(), "requested".into(), b)
    );
    assert_eq!(
        friendship(&frames.next(b).await),
        ("friendship.updated".into(), "requested".into(), a)
    );

    let r = core
        .call("POST", &format!("/friend-requests/{id}/accept"), b, None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["status"], "accepted");
    assert_eq!(r.body["user_id"], json!(a));
    for (user, other, status) in [(a, b, "dnd"), (b, a, "online")] {
        assert_eq!(
            friendship(&frames.next(user).await),
            ("friendship.updated".into(), "accepted".into(), other)
        );
        let p = frames.next(user).await;
        assert_eq!(p["type"], "presence.updated");
        assert_eq!(p["data"], json!({ "user_id": other, "status": status }));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unknown_username_is_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let r = core.befriend_request(a, "nobody").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.body["code"], "not_found");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn refuse_and_cancel(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    let mut frames = core.frames(&[a, b, c]).await;

    let id = core.befriend_request(a, "bob").await.body["friendship_id"]
        .as_str()
        .unwrap()
        .to_owned();
    frames.drain(a).await;
    frames.drain(b).await;
    let r = core
        .call("POST", &format!("/friend-requests/{id}/refuse"), b, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("refused"));
    assert_eq!(friendship(&frames.next(a).await).1, "refused");
    assert_eq!(friendship(&frames.next(b).await).1, "refused");

    let id = core.befriend_request(a, "carol").await.body["friendship_id"]
        .as_str()
        .unwrap()
        .to_owned();
    frames.drain(a).await;
    frames.drain(c).await;
    // Une autre personne que l'auteur : 404 ; le destinataire non plus ne peut pas annuler.
    let r = core
        .call("DELETE", &format!("/friend-requests/{id}"), c, None)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = core
        .call("DELETE", &format!("/friend-requests/{id}"), b, None)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = core
        .call("DELETE", &format!("/friend-requests/{id}"), a, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.status_of(a, c).await.as_deref(), Some("cancelled"));
    assert_eq!(friendship(&frames.next(a).await).1, "cancelled");
    assert_eq!(friendship(&frames.next(c).await).1, "cancelled");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn cross_request_accepts_and_concurrent_cross_requests_leave_one_friendship(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.befriend_request(a, "bob").await;
    let r = core.befriend_request(b, "alice").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["status"], "accepted");
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("accepted"));

    let (c, d) = (core.user("carol").await, core.user("dave").await);
    let (r1, r2) = tokio::join!(
        core.befriend_request(c, "dave"),
        core.befriend_request(d, "carol")
    );
    let mut statuses = [r1.status, r2.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    assert_eq!(core.status_of(c, d).await.as_deref(), Some("accepted"));
    assert_eq!(core.count("SELECT count(*) FROM friendships").await, 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn self_friend_and_duplicate_are_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    let r = core.befriend_request(a, "alice").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
    );
    core.befriend_request(a, "bob").await;
    let r = core.befriend_request(a, "bob").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("request_pending"))
    );
    core.make_friends(a, c, "carol").await;
    let r = core.befriend_request(a, "carol").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("already_friends"))
    );
    let r = core.befriend_request(c, "alice").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("already_friends"))
    );
    let _ = b;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn new_request_rewrites_the_row_and_the_old_id_is_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    let old = core.befriend_request(a, "bob").await.body["friendship_id"]
        .as_str()
        .unwrap()
        .to_owned();
    core.call("POST", &format!("/friend-requests/{old}/refuse"), b, None)
        .await;
    let r = core.befriend_request(b, "alice").await;
    assert_eq!(r.status, StatusCode::CREATED);
    let new = r.body["friendship_id"].as_str().unwrap().to_owned();
    assert_ne!(old, new);
    assert_eq!(core.count("SELECT count(*) FROM friendships").await, 1);
    let r = core
        .call("POST", &format!("/friend-requests/{old}/accept"), a, None)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = core
        .call("POST", &format!("/friend-requests/{new}/accept"), a, None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn friend_and_request_lists(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    let avatar = Uuid::now_v7();
    core.feed(b, "bob", Some(avatar), "2026-12-09T11:00:00Z")
        .await;
    core.responder(&[(b, "away")]).await;
    core.make_friends(a, b, "bob").await;
    core.befriend_request(a, "carol").await;
    core.befriend_request(c, "bob").await;

    let r = core.get("/friends", a).await;
    let friends = r.body["friends"].as_array().unwrap();
    assert_eq!(friends.len(), 1);
    assert_eq!(friends[0]["user_id"], json!(b));
    assert_eq!(friends[0]["username"], "bob");
    assert_eq!(friends[0]["avatar_file_id"], json!(avatar));
    assert_eq!(friends[0]["presence"], "away");
    assert!(friends[0]["since"].as_str().unwrap().ends_with('Z'));

    let r = core.get("/friend-requests", a).await;
    assert_eq!(r.body["incoming"].as_array().unwrap().len(), 0);
    let out = r.body["outgoing"].as_array().unwrap();
    assert_eq!(
        (
            out.len(),
            out[0]["user_id"].clone(),
            out[0]["status"].clone()
        ),
        (1, json!(c), json!("requested"))
    );
    let r = core.get("/friend-requests", b).await;
    let incoming = r.body["incoming"].as_array().unwrap();
    assert_eq!(incoming.len(), 1);
    assert_eq!(incoming[0]["username"], "carol");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unfriend_delivers_removed_to_both_and_non_friend_is_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    core.make_friends(a, b, "bob").await;
    let mut frames = core.frames(&[a, b]).await;
    let r = core.call("DELETE", &format!("/friends/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("removed"));
    assert_eq!(
        friendship(&frames.next(a).await),
        ("friendship.updated".into(), "removed".into(), b)
    );
    assert_eq!(
        friendship(&frames.next(b).await),
        ("friendship.updated".into(), "removed".into(), a)
    );
    let r = core.call("DELETE", &format!("/friends/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = core.call("DELETE", &format!("/friends/{c}"), a, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

// --- Blocage -------------------------------------------------------------------------------

#[sqlx::test(migrator = "MIGRATOR")]
async fn blocking_a_friend_looks_like_an_unfriend_for_the_blocked_user(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.make_friends(a, b, "bob").await;
    let mut frames = core.frames(&[a, b]).await;
    let r = core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("removed"));
    // B : la seule trame est celle d'un retrait d'ami.
    let for_b = frames.drain(b).await;
    assert_eq!(for_b.len(), 1, "{for_b:?}");
    assert_eq!(
        friendship(&for_b[0]),
        ("friendship.updated".into(), "removed".into(), a)
    );
    // A : le retrait, puis `block.updated`.
    let for_a = frames.drain(a).await;
    assert_eq!(for_a.len(), 2, "{for_a:?}");
    assert_eq!(
        friendship(&for_a[0]),
        ("friendship.updated".into(), "removed".into(), b)
    );
    assert_eq!(
        for_a[1],
        json!({ "type": "block.updated", "data": { "user_id": b, "blocked": true } })
    );

    // Répété : 204 et rien de plus.
    let r = core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    frames.none(a).await;
    frames.none(b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn blocking_cancels_the_blockers_own_request_and_keeps_the_blocked_ones(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    core.befriend_request(a, "bob").await;
    core.befriend_request(c, "alice").await;
    let mut frames = core.frames(&[a, b, c]).await;

    core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("cancelled"));
    assert_eq!(
        friendship(&frames.next(b).await),
        ("friendship.updated".into(), "cancelled".into(), a)
    );

    // La demande de C vers A reste `requested` pour C, et C ne reçoit rien.
    core.call("PUT", &format!("/blocks/{c}"), a, None).await;
    assert_eq!(core.status_of(a, c).await.as_deref(), Some("requested"));
    frames.none(c).await;
    let r = core.get("/friend-requests", c).await;
    let out = r.body["outgoing"].as_array().unwrap();
    assert_eq!(
        (out.len(), out[0]["status"].clone()),
        (1, json!("requested"))
    );
    let r = core.get("/friend-requests", a).await;
    assert!(r.body["incoming"].as_array().unwrap().is_empty());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn request_from_a_blocked_user_is_201_and_invisible_to_the_blocker(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    let mut frames = core.frames(&[a, b]).await;
    let r = core.befriend_request(b, "alice").await;
    assert_eq!(
        (r.status, r.body["status"].clone()),
        (StatusCode::CREATED, json!("requested"))
    );
    let id = r.body["friendship_id"].as_str().unwrap().to_owned();
    assert_eq!(
        friendship(&frames.next(b).await),
        ("friendship.updated".into(), "requested".into(), a)
    );
    frames.none(a).await;
    assert!(
        core.get("/friend-requests", a).await.body["incoming"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    for action in ["accept", "refuse"] {
        let r = core
            .call("POST", &format!("/friend-requests/{id}/{action}"), a, None)
            .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("requested"));
    // Le bloqué annule : la trame ne part que vers lui.
    let r = core
        .call("DELETE", &format!("/friend-requests/{id}"), b, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(friendship(&frames.next(b).await).1, "cancelled");
    frames.none(a).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn blocker_requesting_the_blocked_user_is_403(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    let r = core.befriend_request(a, "bob").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("friend_request_refused"))
    );
    assert_eq!(core.count("SELECT count(*) FROM friendships").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn block_edge_cases_unblock_and_list(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    let r = core
        .call("PUT", &format!("/blocks/{}", Uuid::now_v7()), a, None)
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );
    let r = core.call("PUT", &format!("/blocks/{a}"), a, None).await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
    );

    let mut frames = core.frames(&[a, b]).await;
    let r = core.call("DELETE", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    frames.none(a).await;

    core.make_friends(a, b, "bob").await;
    frames.drain(a).await;
    frames.drain(b).await;
    core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    let r = core.get("/blocks", a).await;
    let blocks = r.body["blocks"].as_array().unwrap();
    assert_eq!(
        (
            blocks.len(),
            blocks[0]["user_id"].clone(),
            blocks[0]["username"].clone()
        ),
        (1, json!(b), json!("bob"))
    );
    assert!(blocks[0]["since"].as_str().unwrap().ends_with('Z'));
    assert!(
        core.get("/blocks", b).await.body["blocks"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    frames.drain(a).await;
    frames.drain(b).await;
    let r = core.call("DELETE", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let for_a = frames.drain(a).await;
    assert_eq!(
        for_a,
        vec![json!({ "type": "block.updated", "data": { "user_id": b, "blocked": false } })]
    );
    frames.none(b).await;
    assert!(
        core.get("/blocks", a).await.body["blocks"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("removed"));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn block_and_accept_race_never_ends_accepted(pool: PgPool) {
    let core = Core::new(pool).await;
    for i in 0..8 {
        let (a, b) = (
            core.user(&format!("alice{i}")).await,
            core.user(&format!("bob{i}")).await,
        );
        let id = core.befriend_request(a, &format!("bob{i}")).await.body["friendship_id"]
            .as_str()
            .unwrap()
            .to_owned();
        // A demande, B accepte pendant que A bloque B.
        let (accept_path, block_path) = (
            format!("/friend-requests/{id}/accept"),
            format!("/blocks/{b}"),
        );
        let (accept, block) = tokio::join!(
            core.call("POST", &accept_path, b, None),
            core.call("PUT", &block_path, a, None),
        );
        assert_eq!(block.status, StatusCode::NO_CONTENT);
        assert!(matches!(
            accept.status,
            StatusCode::OK | StatusCode::NOT_FOUND
        ));
        let status = core.status_of(a, b).await.unwrap();
        assert!(status == "removed" || status == "cancelled", "{status}");
        if accept.status == StatusCode::OK {
            assert_eq!(status, "removed");
        }
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleted_actor_cannot_write(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, _b) = (core.user("alice").await, core.user("bob").await);
    sqlx::query("UPDATE profile_copies SET deleted_at = now() WHERE user_id = $1")
        .bind(a)
        .execute(&core.pool)
        .await
        .unwrap();
    let r = core.befriend_request(a, "bob").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("dm_refused"))
    );
    let r = core.befriend_request(a, "nobody").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("dm_refused"))
    );
    assert_eq!(core.count("SELECT count(*) FROM friendships").await, 0);
    let r = core.call("PUT", &format!("/blocks/{_b}"), a, None).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(core.count("SELECT count(*) FROM blocks").await, 0);
}

// --- Présence ------------------------------------------------------------------------------

#[sqlx::test(migrator = "MIGRATOR")]
async fn presence_change_reaches_accepted_friends_only(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    core.make_friends(a, b, "bob").await;
    core.befriend_request(c, "bob").await; // demande en attente : pas une amitié
    let mut frames = core.frames(&[a, b, c]).await;
    // Laisse le temps à l'abonnement de `run_subscriber`.
    tokio::time::sleep(Duration::from_millis(300)).await;
    core.presence_changed(b, "away").await;
    let p = frames.next(a).await;
    assert_eq!(
        p,
        json!({ "type": "presence.updated", "data": { "user_id": b, "status": "away" } })
    );
    frames.none(c).await;
    frames.none(b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn invisible_friend_shows_offline_in_list_and_frame(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.responder(&[(b, "offline")]).await;
    core.make_friends(a, b, "bob").await;
    let r = core.get("/friends", a).await;
    assert_eq!(r.body["friends"][0]["presence"], "offline");
    let mut frames = core.frames(&[a]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    core.presence_changed(b, "offline").await;
    assert_eq!(
        frames.next(a).await["data"],
        json!({ "user_id": b, "status": "offline" })
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn friends_list_has_null_presence_without_responder(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.make_friends(a, b, "bob").await;
    let started = std::time::Instant::now();
    let r = core.get("/friends", a).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["friends"][0]["presence"], Value::Null);
    assert!(started.elapsed() < Duration::from_secs(3));
}
