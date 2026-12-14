//! Tests d'intégration de `core` : droits en propre dans un groupe privé (E05-REQ-03 à 25, 64, 66).

mod support;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

fn problem(r: &Reply) -> (StatusCode, Option<&str>) {
    (r.status, r.body["code"].as_str())
}

fn denied() -> (StatusCode, Option<&'static str>) {
    (StatusCode::FORBIDDEN, Some("permission_denied"))
}

fn missing() -> (StatusCode, Option<&'static str>) {
    (StatusCode::NOT_FOUND, Some("not_found"))
}

fn types(frames: &[Value]) -> Vec<&str> {
    frames.iter().map(|f| f["type"].as_str().unwrap()).collect()
}

async fn grant(core: &Core, actor: Uuid, space: Uuid, target: Uuid, rights: &[&str]) -> Reply {
    core.call(
        "PUT",
        &format!("/spaces/{space}/members/{target}/permissions"),
        actor,
        Some(json!({ "permissions": rights })),
    )
    .await
}

async fn grant_ok(core: &Core, actor: Uuid, space: Uuid, target: Uuid, rights: &[&str]) {
    let r = grant(core, actor, space, target, rights).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}

async fn exclude(core: &Core, actor: Uuid, space: Uuid, target: Uuid) -> Reply {
    core.call(
        "DELETE",
        &format!("/spaces/{space}/members/{target}"),
        actor,
        None,
    )
    .await
}

async fn remove(core: &Core, actor: Uuid, conv: Uuid, message: &Reply) -> Reply {
    let id = message.body["id"].as_str().unwrap();
    core.call(
        "POST",
        &format!("/conversations/{conv}/messages/{id}/removal"),
        actor,
        None,
    )
    .await
}

async fn add(core: &Core, actor: Uuid, space: Uuid, target: Uuid) -> Reply {
    core.call(
        "POST",
        &format!("/spaces/{space}/members"),
        actor,
        Some(json!({ "user_id": target })),
    )
    .await
}

/// D : T rendu ami de A, ajouté au groupe, avec `view_audit_log` en propre.
async fn with_d(core: &Core, g: &Trio) -> Uuid {
    core.make_friends(g.a, g.t, "tom").await;
    let r = add(core, g.a, g.space, g.t).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    grant_ok(core, g.a, g.space, g.t, &["view_audit_log"]).await;
    g.t
}

async fn space_of(core: &Core, user: Uuid, space: Uuid) -> Value {
    let r = core.get(&format!("/spaces/{space}"), user).await;
    assert_eq!(r.status, StatusCode::OK);
    r.body
}

async fn audit_count(core: &Core, action: &'static str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = $1")
        .bind(action)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn grant_changes_the_member_and_delivers(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let mut frames = core.frames(&[g.a, g.b, g.c]).await;
    let r = grant(&core, g.a, g.space, g.b, &["kick_members"]).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["permissions"], json!(["kick_members"]));
    let got = frames.drain(g.b).await;
    assert_eq!(types(&got), ["member.updated", "space.updated"]);
    assert_eq!(got[1]["data"]["space"]["my_rank"], json!(1));
    assert_eq!(types(&frames.drain(g.a).await), ["member.updated"]);
    assert_eq!(types(&frames.drain(g.c).await), ["member.updated"]);
    // Rejouer : rien d'écrit, rien de livré.
    let r = grant(&core, g.a, g.space, g.b, &["kick_members"]).await;
    assert_eq!(r.status, StatusCode::OK);
    frames.none(g.b).await;
    assert_eq!(audit_count(&core, "member.permissions_changed").await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn grant_is_audited(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    grant_ok(&core, g.a, g.space, g.b, &["kick_members"]).await;
    let (actor, target, details): (Uuid, Uuid, Value) = sqlx::query_as(
        "SELECT actor_id, target_user_id, details FROM audit_log \
         WHERE action = 'member.permissions_changed'",
    )
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!((actor, target), (g.a, g.b));
    assert_eq!(details, json!({ "permissions": ["kick_members"] }));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn kick_right_excludes_a_peer(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    grant_ok(&core, g.a, g.space, g.b, &["kick_members"]).await;
    let mut frames = core.frames(&[g.a, g.b, g.c]).await;
    let r = exclude(&core, g.b, g.space, g.c).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(types(&frames.drain(g.a).await), ["member.left"]);
    assert_eq!(types(&frames.drain(g.b).await), ["member.left"]);
    assert_eq!(types(&frames.drain(g.c).await), ["space.removed"]);
    assert_eq!(audit_count(&core, "member.excluded").await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn exclusion_needs_rank_over_the_target(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let d = with_d(&core, &g).await;
    grant_ok(&core, g.a, g.space, g.b, &["kick_members"]).await;
    let r = exclude(&core, g.b, g.space, d).await;
    assert_eq!(problem(&r), denied());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_admin_cannot_be_excluded(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    grant_ok(&core, g.a, g.space, g.b, &["kick_members"]).await;
    let r = exclude(&core, g.b, g.space, g.a).await;
    assert_eq!(problem(&r), denied());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn without_rights_exclusion_and_removal_are_denied(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let d = with_d(&core, &g).await;
    let m = core.say(g.b, g.conv, "salut").await;
    assert_eq!(m.status, StatusCode::CREATED, "{:?}", m.body);
    assert_eq!(problem(&exclude(&core, g.c, g.space, d).await), denied());
    assert_eq!(problem(&remove(&core, g.c, g.conv, &m).await), denied());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn only_the_admin_sets_rights(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    grant_ok(&core, g.a, g.space, g.b, &["kick_members"]).await;
    let r = grant(&core, g.b, g.space, g.c, &["kick_members"]).await;
    assert_eq!(problem(&r), denied());
    let r = grant(&core, g.b, g.space, g.a, &[]).await;
    assert_eq!(problem(&r), denied());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn groups_refuse_role_and_webhook_rights(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    for right in ["manage_roles", "manage_webhooks"] {
        let r = grant(&core, g.a, g.space, g.b, &[right]).await;
        assert_eq!(
            problem(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
        );
    }
    assert_eq!(audit_count(&core, "member.permissions_changed").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_admin_grants_a_right_it_holds(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let r = grant(&core, g.a, g.space, g.b, &["ban_members"]).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn nobody_targets_themselves(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let cannot = (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"));
    assert_eq!(problem(&grant(&core, g.a, g.space, g.a, &[]).await), cannot);
    assert_eq!(problem(&exclude(&core, g.a, g.space, g.a).await), cannot);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn invite_right_opens_adds_under_admin_only(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    core.make_friends(g.c, g.t, "tom").await;
    let r = add(&core, g.c, g.space, g.t).await;
    assert_eq!(problem(&r), denied());
    grant_ok(&core, g.a, g.space, g.c, &["invite_members"]).await;
    let r = add(&core, g.c, g.space, g.t).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn all_members_policy_gives_invite_members(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let mut frames = core.frames(&[g.c]).await;
    let r = core
        .call(
            "PATCH",
            &format!("/groups/{}", g.space),
            g.a,
            Some(json!({ "add_policy": "all_members" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let got = frames.drain(g.c).await;
    let space = got
        .iter()
        .find(|f| f["type"] == "space.updated")
        .expect("space.updated");
    let space = &space["data"]["space"];
    assert!(
        space["my_permissions"]
            .as_array()
            .unwrap()
            .contains(&json!("invite_members"))
    );
    assert_eq!(space["my_rank"], json!(0));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_admin_view_has_eight_rights_and_no_rank(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let space = space_of(&core, g.a, g.space).await;
    assert_eq!(space["my_permissions"].as_array().unwrap().len(), 8);
    assert_eq!(space["my_rank"], Value::Null);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn manage_messages_removes_a_message(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    grant_ok(&core, g.a, g.space, g.b, &["manage_messages"]).await;
    let m = core.say(g.c, g.conv, "oups").await;
    assert_eq!(m.status, StatusCode::CREATED, "{:?}", m.body);
    let r = remove(&core, g.b, g.conv, &m).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let state: String = sqlx::query_scalar("SELECT state FROM messages WHERE id = $1")
        .bind(m.body["id"].as_str().unwrap().parse::<Uuid>().unwrap())
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(state, "removed");
    assert_eq!(audit_count(&core, "message.removed").await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn role_route_stays_404_on_a_group(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/roles", g.space, g.b),
            g.a,
            Some(json!({ "role_ids": [] })),
        )
        .await;
    assert_eq!(problem(&r), missing());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn non_members_get_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    assert_eq!(
        problem(&grant(&core, g.t, g.space, g.b, &[]).await),
        missing()
    );
    assert_eq!(problem(&exclude(&core, g.t, g.space, g.b).await), missing());
    // Admin, cible non-membre : 404 et aucune écriture.
    let r = grant(&core, g.a, g.space, g.t, &["kick_members"]).await;
    assert_eq!(problem(&r), missing());
    assert_eq!(audit_count(&core, "member.permissions_changed").await, 0);
}
