//! Tests d'intégration de `core` : lecture du journal d'audit (E05-REQ-68 à 70 ; INV-1, INV-2,
//! INV-8).

mod support;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

fn id(v: &Value) -> Uuid {
    v.as_str().unwrap().parse().unwrap()
}

fn problem(r: &Reply) -> (StatusCode, Option<&str>) {
    (r.status, r.body["code"].as_str())
}

async fn ok(core: &Core, method: &str, path: &str, user: Uuid, body: Option<Value>) -> Reply {
    let r = core.call(method, path, user, body).await;
    assert!(r.status.is_success(), "{method} {path} {:?}", r.body);
    r
}

async fn give_view(core: &Core, k: &Club, user: Uuid) {
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{user}/permissions", k.space),
            k.a,
            Some(json!({ "permissions": ["view_audit_log"] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}

async fn seed_rows(pool: &PgPool, space: Uuid, actor: Uuid, n: i64) {
    sqlx::query(
        "INSERT INTO audit_log (id, space_id, actor_kind, actor_id, action, created_at) \
         SELECT gen_random_uuid(), $1, 'user', $2, 'member.unmuted', \
                '2026-01-01T00:00:00Z'::timestamptz + g * interval '1 second' \
         FROM generate_series(1, $3) g",
    )
    .bind(space)
    .bind(actor)
    .bind(n)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn pages_follow_created_at_then_id_and_limits_are_checked(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    give_view(&core, &k, k.b).await;
    seed_rows(&core.pool, k.space, k.a, 5).await;
    let path = format!("/spaces/{}/audit-log", k.space);
    let all = core.get(&path, k.b).await;
    assert_eq!(all.status, StatusCode::OK, "{:?}", all.body);
    let all = all.body["entries"].as_array().unwrap().clone();
    assert_eq!(all.len(), 6);
    let first = core.get(&format!("{path}?limit=2"), k.b).await.body["entries"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(first, all[..2]);
    let last = first[1]["id"].as_str().unwrap();
    let second = core
        .get(&format!("{path}?limit=2&before={last}"), k.b)
        .await
        .body["entries"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(second, all[2..4]);
    // `before` inconnu : page vide ; illisible : 422.
    let unknown = core
        .get(&format!("{path}?before={}", Uuid::now_v7()), k.b)
        .await;
    assert_eq!(unknown.body["entries"].as_array().unwrap().len(), 0);
    for bad in ["limit=0", "limit=101", "limit=x", "before=x"] {
        let r = core.get(&format!("{path}?{bad}"), k.b).await;
        assert_eq!(
            problem(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
            "{bad}"
        );
    }
    // 100 est la borne haute admise.
    assert_eq!(
        core.get(&format!("{path}?limit=100"), k.b).await.status,
        StatusCode::OK
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn default_page_is_fifty_rows(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    seed_rows(&core.pool, k.space, k.a, 60).await;
    let r = core
        .get(&format!("/spaces/{}/audit-log", k.space), k.a)
        .await;
    assert_eq!(r.body["entries"].as_array().unwrap().len(), 50);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn usernames_are_current_and_null_for_a_pseudonym(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    ok(
        &core,
        "PUT",
        &format!("/spaces/{}/members/{}/mute", k.space, k.c),
        k.a,
        Some(json!({ "duration_seconds": 300 })),
    )
    .await;
    assert!(
        core.feed(k.c, "carolyne", None, "2026-12-10T10:00:00Z")
            .await
    );
    let r = core
        .get(&format!("/spaces/{}/audit-log", k.space), k.a)
        .await;
    let e = &r.body["entries"][0];
    assert_eq!(e["action"], "member.muted");
    assert_eq!(e["actor_kind"], "user");
    assert_eq!(e["actor_username"], "alice");
    assert_eq!(e["target_username"], "carolyne");
    assert_eq!(id(&e["target_user_id"]), k.c);
    assert!(e["created_at"].as_str().unwrap().ends_with('Z'));
    // Compte supprimé : l'id est un pseudonyme sans copie de profil.
    assert!(core.delete_account(k.c).await);
    let r = core
        .get(&format!("/spaces/{}/audit-log", k.space), k.a)
        .await;
    let e = &r.body["entries"][0];
    assert_ne!(id(&e["target_user_id"]), k.c);
    assert!(e["target_username"].is_null());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn reading_needs_the_right_and_membership(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let path = format!("/spaces/{}/audit-log", k.space);
    let r = core.get(&path, k.c).await;
    assert_eq!(
        problem(&r),
        (StatusCode::FORBIDDEN, Some("permission_denied"))
    );
    let r = core.get(&path, k.t).await;
    assert_eq!(problem(&r), (StatusCode::NOT_FOUND, Some("not_found")));
    // Le propriétaire a tous les droits.
    assert_eq!(core.get(&path, k.a).await.status, StatusCode::OK);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn in_a_group_only_the_admin_reads(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let path = format!("/spaces/{}/audit-log", t.space);
    assert_eq!(core.get(&path, t.a).await.status, StatusCode::OK);
    assert_eq!(core.get(&path, t.b).await.status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn every_e05_action_leaves_sober_details(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let s = k.space;
    let secret = "texte-secret-de-message";
    // Rôles.
    let mut roles = vec![];
    for name in ["rôle-un", "rôle-deux"] {
        let r = ok(
            &core,
            "POST",
            &format!("/servers/{s}/roles"),
            k.a,
            Some(json!({ "name": name, "permissions": ["mute_members"] })),
        )
        .await;
        roles.push(id(&r.body["role_id"]));
    }
    ok(
        &core,
        "PATCH",
        &format!("/servers/{s}/roles/{}", roles[0]),
        k.a,
        Some(json!({ "name": "rôle-un-bis", "permissions": ["mute_members", "kick_members"] })),
    )
    .await;
    ok(
        &core,
        "PUT",
        &format!("/servers/{s}/roles/order"),
        k.a,
        Some(json!({ "role_ids": [roles[1], roles[0]] })),
    )
    .await;
    ok(
        &core,
        "PUT",
        &format!("/spaces/{s}/members/{}/roles", k.b),
        k.a,
        Some(json!({ "role_ids": [roles[0]] })),
    )
    .await;
    ok(
        &core,
        "PUT",
        &format!("/spaces/{s}/members/{}/permissions", k.b),
        k.a,
        Some(json!({ "permissions": ["manage_messages", "ban_members"] })),
    )
    .await;
    ok(
        &core,
        "PATCH",
        &format!("/servers/{s}/default-permissions"),
        k.a,
        Some(json!({ "permissions": ["invite_members", "mute_members"] })),
    )
    .await;
    ok(
        &core,
        "PUT",
        &format!("/servers/{s}/channels/{}/access", k.conv),
        k.a,
        Some(json!({ "private": true, "role_ids": [roles[0]] })),
    )
    .await;
    ok(
        &core,
        "PUT",
        &format!("/servers/{s}/channels/{}/access", k.conv),
        k.a,
        Some(json!({ "private": false, "role_ids": [] })),
    )
    .await;
    ok(
        &core,
        "DELETE",
        &format!("/servers/{s}/roles/{}", roles[1]),
        k.a,
        None,
    )
    .await;
    // Muet, levée, ban, levée, exclusion.
    ok(
        &core,
        "PUT",
        &format!("/spaces/{s}/members/{}/mute", k.c),
        k.a,
        Some(json!({ "duration_seconds": 300 })),
    )
    .await;
    ok(
        &core,
        "DELETE",
        &format!("/spaces/{s}/members/{}/mute", k.c),
        k.a,
        None,
    )
    .await;
    ok(
        &core,
        "PUT",
        &format!("/spaces/{s}/bans/{}", k.t),
        k.a,
        None,
    )
    .await;
    ok(
        &core,
        "DELETE",
        &format!("/spaces/{s}/bans/{}", k.t),
        k.a,
        None,
    )
    .await;
    ok(
        &core,
        "DELETE",
        &format!("/spaces/{s}/members/{}", k.c),
        k.a,
        None,
    )
    .await;
    // Alertes confirmée et rejetée.
    let mut alerts = vec![];
    for _ in 0..2 {
        let m = id(&core.say(k.b, k.conv, secret).await.body["id"]);
        ok(
            &core,
            "POST",
            &format!("/conversations/{}/messages/{m}/reports", k.conv),
            k.a,
            None,
        )
        .await;
        let list = core.get(&format!("/spaces/{s}/alerts"), k.a).await;
        alerts.push(id(&list.body["alerts"][0]["alert_id"]));
        let what = if alerts.len() == 1 {
            "confirm"
        } else {
            "reject"
        };
        ok(
            &core,
            "POST",
            &format!("/spaces/{s}/alerts/{}/{what}", alerts[alerts.len() - 1]),
            k.a,
            None,
        )
        .await;
    }
    let r = core
        .get(&format!("/spaces/{s}/audit-log?limit=100"), k.a)
        .await;
    let entries = r.body["entries"].as_array().unwrap();
    let actions: Vec<&str> = entries
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    for wanted in [
        "role.created",
        "role.updated",
        "role.deleted",
        "roles.reordered",
        "member.roles_changed",
        "member.permissions_changed",
        "server.permissions_changed",
        "channel.access_changed",
        "member.muted",
        "member.unmuted",
        "member.banned",
        "member.unbanned",
        "member.excluded",
        "message.removed",
        "alert.confirmed",
        "alert.rejected",
    ] {
        assert!(actions.contains(&wanted), "{wanted} absent de {actions:?}");
    }
    let ids = [k.a, k.b, k.c, k.t].map(|u| u.to_string());
    for e in entries {
        let details = e["details"].to_string();
        for needle in ids.iter().map(String::as_str).chain([
            "alice",
            "bob",
            "carol",
            "tom",
            secret,
            "rôle-un",
            "rôle-deux",
        ]) {
            assert!(!details.contains(needle), "{needle} dans {details}");
        }
    }
}
