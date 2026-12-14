//! Tests d'intégration de `core` : réglages d'un groupe (E03-REQ-13 à 16). Harnais dans `support`.

mod support;

use axum::http::StatusCode;
use base64::{Engine, engine::general_purpose::STANDARD};
use common::ticket::{TicketAct, TicketVerifier};
use core_service::MIGRATOR;
use ed25519_dalek::SigningKey;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

async fn patch(core: &Core, user: Uuid, space: Uuid, body: Value) -> Reply {
    core.call("PATCH", &format!("/spaces/{space}"), user, Some(body))
        .await
}

async fn ticket(core: &Core, user: Uuid, space: Uuid, slot: &str) -> Reply {
    core.call(
        "POST",
        &format!("/spaces/{space}/image-upload-tickets"),
        user,
        Some(json!({ "slot": slot })),
    )
    .await
}

async fn released(core: &Core) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'core.file.released' ORDER BY created_at, id",
    )
    .fetch_all(&core.pool)
    .await
    .unwrap()
}

fn code(r: &Reply) -> (StatusCode, Option<String>) {
    (r.status, r.body["code"].as_str().map(str::to_owned))
}

fn invalid() -> (StatusCode, Option<String>) {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Some("validation_failed".into()),
    )
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn name_is_trimmed_cleared_and_delivered_to_every_member(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = patch(&core, t.a, t.space, json!({ "name": " Projet " })).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["name"], json!("Projet"));
    for u in [t.a, t.b, t.c] {
        let f = frames.next(u).await;
        assert_eq!(f["type"], json!("space.updated"));
        assert_eq!(without_rights(&f["data"]["space"]), without_rights(&r.body));
        let admin = u == t.a;
        assert_eq!(
            f["data"]["space"]["my_permissions"]
                .as_array()
                .unwrap()
                .len(),
            if admin { 8 } else { 0 }
        );
        assert_eq!(
            f["data"]["space"]["my_rank"],
            if admin { Value::Null } else { json!(0) }
        );
    }
    let r = patch(&core, t.a, t.space, json!({ "name": null })).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["name"], Value::Null);
    for u in [t.a, t.b, t.c] {
        assert_eq!(frames.next(u).await["type"], json!("space.updated"));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn bad_bodies_write_nothing_and_send_no_frame(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let mut frames = core.frames(&[t.a, t.b]).await;
    for body in [
        json!({ "name": "x".repeat(101) }),
        json!({ "name": "   " }),
        json!({ "name": "" }),
        json!({ "icon_file_id": "x" }),
        json!({ "icon_file_id": 12 }),
        json!({ "background_file_id": { "a": 1 } }),
        json!({}),
    ] {
        let r = patch(&core, t.a, t.space, body.clone()).await;
        assert_eq!(code(&r), invalid(), "{body}");
    }
    let r = patch(&core, t.a, t.space, json!({ "name": "é".repeat(100) })).await;
    assert_eq!(r.status, StatusCode::OK);
    frames.next(t.a).await;
    frames.next(t.b).await;
    frames.none(t.a).await;
    assert_eq!(released(&core).await.len(), 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn images_are_stored_kept_by_a_name_only_patch_and_released_on_replace_or_clear(
    pool: PgPool,
) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let (f, f2, g, g2) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let r = patch(&core, t.a, t.space, json!({ "icon_file_id": f })).await;
    for u in [t.a, t.b, t.c] {
        let fr = frames.next(u).await;
        assert_eq!(fr["type"], json!("space.updated"));
        assert_eq!(
            without_rights(&fr["data"]["space"]),
            without_rights(&r.body)
        );
        let admin = u == t.a;
        assert_eq!(
            fr["data"]["space"]["my_rank"],
            if admin { Value::Null } else { json!(0) }
        );
    }
    assert_eq!(
        (r.status, &r.body["icon_file_id"]),
        (StatusCode::OK, &json!(f))
    );
    let r = patch(&core, t.a, t.space, json!({ "background_file_id": g })).await;
    assert_eq!(r.body["background_file_id"], json!(g));
    assert_eq!(released(&core).await.len(), 0);
    // Nom seul : la photo reste.
    let r = patch(&core, t.a, t.space, json!({ "name": "Projet" })).await;
    assert_eq!(r.body["icon_file_id"], json!(f));
    assert_eq!(r.body["background_file_id"], json!(g));
    assert_eq!(released(&core).await.len(), 0);
    // Même fichier : rien.
    let r = patch(&core, t.a, t.space, json!({ "icon_file_id": f })).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(released(&core).await.len(), 0);
    // Remplacement.
    let r = patch(&core, t.a, t.space, json!({ "icon_file_id": f2 })).await;
    assert_eq!(r.body["icon_file_id"], json!(f2));
    assert_eq!(
        released(&core).await,
        vec![json!({ "file_id": f, "owner_id": t.space })]
    );
    // Effacement.
    let r = patch(&core, t.a, t.space, json!({ "icon_file_id": null })).await;
    assert_eq!(r.body["icon_file_id"], Value::Null);
    assert_eq!(released(&core).await.len(), 2);
    assert_eq!(released(&core).await[1]["file_id"], json!(f2));
    // Fond : remplacement puis effacement.
    let r = patch(&core, t.a, t.space, json!({ "background_file_id": g2 })).await;
    assert_eq!(r.body["background_file_id"], json!(g2));
    let r = patch(&core, t.a, t.space, json!({ "background_file_id": null })).await;
    assert_eq!(r.body["background_file_id"], Value::Null);
    let got = released(&core).await;
    assert_eq!(got.len(), 4);
    assert_eq!(got[2], json!({ "file_id": g, "owner_id": t.space }));
    assert_eq!(got[3], json!({ "file_id": g2, "owner_id": t.space }));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn last_member_leaving_releases_both_images(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let (f, g) = (Uuid::now_v7(), Uuid::now_v7());
    patch(
        &core,
        t.a,
        t.space,
        json!({ "icon_file_id": f, "background_file_id": g }),
    )
    .await;
    assert_eq!(released(&core).await.len(), 0);
    for u in [t.b, t.c, t.a] {
        let r = core
            .call(
                "DELETE",
                &format!("/spaces/{}/members/me", t.space),
                u,
                None,
            )
            .await;
        assert_eq!(r.status, StatusCode::NO_CONTENT);
    }
    let got = released(&core).await;
    assert_eq!(got.len(), 2);
    assert!(got.contains(&json!({ "file_id": f, "owner_id": t.space })));
    assert!(got.contains(&json!({ "file_id": g, "owner_id": t.space })));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn only_the_admin_may_patch_or_ask_a_ticket_and_a_stranger_gets_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let mut frames = core.frames(&[t.a, t.b]).await;
    let denied = (StatusCode::FORBIDDEN, Some("permission_denied".into()));
    let missing = (StatusCode::NOT_FOUND, Some("not_found".into()));
    let body = json!({ "name": "x", "icon_file_id": Uuid::now_v7() });
    assert_eq!(
        code(&patch(&core, t.b, t.space, body.clone()).await),
        denied
    );
    assert_eq!(code(&ticket(&core, t.b, t.space, "icon").await), denied);
    assert_eq!(code(&patch(&core, t.t, t.space, body).await), missing);
    assert_eq!(code(&ticket(&core, t.t, t.space, "icon").await), missing);
    assert_eq!(
        code(&patch(&core, t.a, Uuid::now_v7(), json!({ "name": "x" })).await),
        missing
    );
    assert_eq!(
        core.count("SELECT count(*) FROM spaces WHERE name IS NOT NULL")
            .await,
        0
    );
    assert_eq!(released(&core).await.len(), 0);
    frames.none(t.a).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn tickets_carry_the_slot_purpose_owner_and_bounds(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let public = SigningKey::from_bytes(&[TICKET_SEED; 32])
        .verifying_key()
        .to_bytes();
    let verifier =
        TicketVerifier::from_env_value(&format!("{TICKET_KID}={}", STANDARD.encode(public)))
            .unwrap();
    for (slot, purpose, bound) in [
        ("icon", "space_icon", 2_097_152),
        ("background", "space_background", 5_242_880),
    ] {
        let r = ticket(&core, t.a, t.space, slot).await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
        let token = r.body["ticket"].as_str().unwrap();
        assert_eq!(
            r.body["upload_url"],
            json!(format!("/api/media/files?ticket={token}"))
        );
        let at = r.body["expires_at"].as_str().unwrap().as_bytes();
        assert_eq!(at.len(), 20);
        for (i, c) in at.iter().enumerate() {
            match i {
                4 | 7 => assert_eq!(*c, b'-'),
                10 => assert_eq!(*c, b'T'),
                13 | 16 => assert_eq!(*c, b':'),
                19 => assert_eq!(*c, b'Z'),
                _ => assert!(c.is_ascii_digit()),
            }
        }
        let claims = verifier.verify(token).unwrap();
        assert_eq!(claims.iss, "core");
        assert_eq!(claims.exp - claims.iat, 300);
        match claims.act {
            TicketAct::Upload {
                purpose: p,
                owner_id,
                max_bytes,
                types,
            } => {
                assert_eq!(p, purpose);
                assert_eq!(owner_id, t.space);
                assert_eq!(max_bytes, bound);
                assert_eq!(types, vec!["image/jpeg", "image/png"]);
            }
            other => panic!("billet inattendu : {other:?}"),
        }
    }
    for slot in ["avatar", ""] {
        assert_eq!(code(&ticket(&core, t.a, t.space, slot).await), invalid());
    }
}
