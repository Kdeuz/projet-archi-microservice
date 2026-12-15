//! Tests d'intégration de `core` : épingles (E06-REQ-04 à 07, 16 à 20, INV-1, INV-4, INV-5).

mod support;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

fn base(conv: Uuid, id: &Value) -> String {
    format!("/conversations/{conv}/messages/{}", id.as_str().unwrap())
}

async fn pin(core: &Core, user: Uuid, conv: Uuid, id: &Value) -> Reply {
    core.call("PUT", &format!("{}/pin", base(conv, id)), user, None)
        .await
}

async fn unpin(core: &Core, user: Uuid, conv: Uuid, id: &Value) -> Reply {
    core.call("DELETE", &format!("{}/pin", base(conv, id)), user, None)
        .await
}

async fn pins(core: &Core, user: Uuid, conv: Uuid) -> Reply {
    core.get(&format!("/conversations/{conv}/pins"), user).await
}

async fn conv_seq(core: &Core, conv: Uuid) -> i64 {
    sqlx::query_scalar("SELECT seq FROM conversations WHERE id = $1")
        .bind(conv)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn audit_rows(core: &Core) -> i64 {
    core.count("SELECT count(*) FROM audit_log").await
}

/// B reçoit `manage_messages` par un rôle.
async fn make_moderator(core: &Core, k: &Club, user: Uuid) {
    let r = core
        .call(
            "POST",
            &format!("/servers/{}/roles", k.space),
            k.a,
            Some(json!({ "name": "modo", "permissions": ["manage_messages"] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let role = r.body["role_id"].clone();
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{user}/roles", k.space),
            k.a,
            Some(json!({ "role_ids": [role] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn pinning_needs_manage_messages_in_a_channel(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.c, k.conv, "à garder").await.body["id"].clone();
    let r = pin(&core, k.b, k.conv, &m).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.body["code"], json!("permission_denied"));
    let r = unpin(&core, k.b, k.conv, &m).await;
    assert_eq!(r.body["code"], json!("permission_denied"));
    assert_eq!(conv_seq(&core, k.conv).await, 1);
    make_moderator(&core, &k, k.b).await;
    let audit = audit_rows(&core).await;
    let mut frames = core.frames(&[k.a, k.c]).await;
    let r = pin(&core, k.b, k.conv, &m).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert!(r.body["pinned_at"].is_string());
    assert_eq!(conv_seq(&core, k.conv).await, 2);
    assert_eq!(audit_rows(&core).await, audit);
    for user in [k.a, k.c] {
        let f = frames.next(user).await;
        assert_eq!(f["type"], json!("message.updated"));
        assert_eq!(f["data"]["seq"], json!(2));
        assert!(f["data"]["message"]["pinned_at"].is_string());
    }
    // Déjà épinglé : aucun `seq`, aucune trame.
    let again = pin(&core, k.a, k.conv, &m).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body["pinned_at"], r.body["pinned_at"]);
    assert_eq!(conv_seq(&core, k.conv).await, 2);
    frames.none(k.a).await;
    let r = unpin(&core, k.a, k.conv, &m).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.body["pinned_at"].is_null());
    assert_eq!(conv_seq(&core, k.conv).await, 3);
    let r = unpin(&core, k.a, k.conv, &m).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(conv_seq(&core, k.conv).await, 3);
    assert_eq!(audit_rows(&core).await, audit);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_muted_member_cannot_pin_and_an_outsider_sees_nothing(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.c, k.conv, "x").await.body["id"].clone();
    make_moderator(&core, &k, k.b).await;
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/mute", k.space, k.b),
            k.a,
            Some(json!({ "duration_seconds": 300 })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let r = pin(&core, k.b, k.conv, &m).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.body["code"], json!("member_muted"));
    assert!(r.body["muted_until"].is_string());
    let r = unpin(&core, k.b, k.conv, &m).await;
    assert_eq!(r.body["code"], json!("member_muted"));
    // Étranger au serveur.
    assert_eq!(
        pin(&core, k.t, k.conv, &m).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(pins(&core, k.t, k.conv).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_private_channel_hides_pins_from_non_readers(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.a, k.conv, "x").await.body["id"].clone();
    let r = core
        .call(
            "PUT",
            &format!("/servers/{}/channels/{}/access", k.space, k.conv),
            k.a,
            Some(json!({ "private": true, "role_ids": [] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        pin(&core, k.c, k.conv, &m).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        unpin(&core, k.c, k.conv, &m).await.status,
        StatusCode::NOT_FOUND
    );
    let r = pins(&core, k.c, k.conv).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.body["code"], json!("not_found"));
    assert_eq!(pins(&core, k.a, k.conv).await.status, StatusCode::OK);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn in_a_dm_either_participant_pins_until_the_friendship_ends(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, a, b) = core.open_dm("alice", "bob").await;
    let m = core.say(a, conv, "salut").await.body["id"].clone();
    for user in [a, b] {
        assert_eq!(pin(&core, user, conv, &m).await.status, StatusCode::OK);
        assert_eq!(unpin(&core, user, conv, &m).await.status, StatusCode::OK);
    }
    assert_eq!(pin(&core, b, conv, &m).await.status, StatusCode::OK);
    let r = core.call("DELETE", &format!("/friends/{b}"), a, None).await;
    assert!(r.status.is_success(), "{:?}", r.body);
    for r in [
        pin(&core, a, conv, &m).await,
        unpin(&core, b, conv, &m).await,
    ] {
        assert_eq!(r.status, StatusCode::FORBIDDEN);
        assert_eq!(r.body["code"], json!("dm_refused"));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn an_erased_message_cannot_be_pinned(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let gone = core.say(k.b, k.conv, "a").await.body["id"].clone();
    let removed = core.say(k.b, k.conv, "b").await.body["id"].clone();
    core.call("DELETE", &base(k.conv, &gone), k.b, None).await;
    core.call(
        "POST",
        &format!("{}/removal", base(k.conv, &removed)),
        k.a,
        None,
    )
    .await;
    for (id, code) in [(&gone, "message_deleted"), (&removed, "message_removed")] {
        for r in [
            pin(&core, k.a, k.conv, id).await,
            unpin(&core, k.a, k.conv, id).await,
        ] {
            assert_eq!(r.status, StatusCode::CONFLICT);
            assert_eq!(r.body["code"], json!(code));
        }
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_fiftieth_pin_is_the_last_and_concurrent_pins_race_cleanly(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let mut ids = vec![];
    for i in 0..52 {
        ids.push(core.say(k.a, k.conv, &format!("m{i}")).await.body["id"].clone());
    }
    for id in &ids[..49] {
        assert_eq!(pin(&core, k.a, k.conv, id).await.status, StatusCode::OK);
    }
    let (r1, r2) = tokio::join!(
        pin(&core, k.a, k.conv, &ids[49]),
        pin(&core, k.a, k.conv, &ids[50])
    );
    let mut statuses = [r1.status.as_u16(), r2.status.as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 409]);
    let full = if r1.status == StatusCode::CONFLICT {
        r1
    } else {
        r2
    };
    assert_eq!(full.body["code"], json!("pins_full"));
    assert_eq!(
        core.count("SELECT count(*) FROM messages WHERE pinned_at IS NOT NULL")
            .await,
        50
    );
    // Aucun `seq` consommé par le refus.
    assert_eq!(conv_seq(&core, k.conv).await, 52 + 50);
    let r = pin(&core, k.a, k.conv, &ids[51]).await;
    assert_eq!(r.body["code"], json!("pins_full"));
    // Désépingler libère une place.
    assert_eq!(
        unpin(&core, k.a, k.conv, &ids[0]).await.status,
        StatusCode::OK
    );
    assert_eq!(
        pin(&core, k.a, k.conv, &ids[51]).await.status,
        StatusCode::OK
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn pins_list_the_latest_pin_first_with_the_callers_view(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let mut ids = vec![];
    for i in 0..3 {
        ids.push(core.say(k.b, k.conv, &format!("m{i}")).await.body["id"].clone());
    }
    for i in [1usize, 0, 2] {
        assert_eq!(
            pin(&core, k.a, k.conv, &ids[i]).await.status,
            StatusCode::OK
        );
    }
    core.call(
        "PUT",
        &format!("{}/reactions/%F0%9F%91%8D", base(k.conv, &ids[1])),
        k.b,
        None,
    )
    .await;
    let r = pins(&core, k.b, k.conv).await;
    assert_eq!(r.status, StatusCode::OK);
    let got: Vec<&Value> = r.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| &m["id"])
        .collect();
    assert_eq!(got, vec![&ids[2], &ids[0], &ids[1]]);
    assert_eq!(r.body["messages"][2]["reactions"][0]["me"], json!(true));
    let r = pins(&core, k.a, k.conv).await;
    assert_eq!(r.body["messages"][2]["reactions"][0]["me"], json!(false));
    let empty = pins(&core, k.a, Uuid::now_v7()).await;
    assert_eq!(empty.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn in_a_group_only_the_admin_pins(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let m = core.say(g.b, g.conv, "à garder").await.body["id"].clone();
    let r = pin(&core, g.b, g.conv, &m).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{:?}", r.body);
    assert_eq!(r.body["code"], json!("permission_denied"));
    let r = pin(&core, g.a, g.conv, &m).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert!(r.body["pinned_at"].is_string());
}
