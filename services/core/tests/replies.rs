//! Tests d'intégration de `core` : réponses citées (E06-REQ-07, 21 à 24, INV-7).

mod support;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

async fn post(core: &Core, user: Uuid, conv: Uuid, body: Value) -> Reply {
    let t = token(7, KID, "messagerie", user, now() + 900);
    core.send(
        Request::builder()
            .method("POST")
            .uri(format!("/conversations/{conv}/messages"))
            .header(header::COOKIE, format!("access_token={t}"))
            .header("Idempotency-Key", Uuid::now_v7().to_string())
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await
}

fn code(r: &Reply) -> &str {
    r.body["code"].as_str().unwrap_or_default()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_reply_carries_a_200_scalar_excerpt_in_every_view(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let text = "👍".repeat(300);
    let cited = core.say(k.b, k.conv, &text).await.body;
    let mut frames = core.frames(&[k.a, k.b]).await;
    let r = post(
        &core,
        k.a,
        k.conv,
        json!({ "content": "oui", "reply_to_id": cited["id"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let reply_to = &r.body["reply_to"];
    assert_eq!(reply_to["id"], cited["id"]);
    assert_eq!(reply_to["author_id"], json!(k.b));
    assert_eq!(reply_to["state"], json!("sent"));
    assert_eq!(reply_to["content"].as_str().unwrap().chars().count(), 200);
    let frame = frames.next(k.b).await;
    assert_eq!(frame["data"]["message"]["reply_to"], *reply_to, "{frame}");
    let h = core
        .get(&format!("/conversations/{}/messages", k.conv), k.b)
        .await;
    let last = h.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == r.body["id"])
        .unwrap()
        .clone();
    assert_eq!(last["reply_to"], *reply_to);
    // Sans cible : `null`.
    assert!(cited["reply_to"].is_null());
    assert_eq!(
        cited["mentions"],
        json!({ "user_ids": [], "role_ids": [], "everyone": false })
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_bad_target_is_refused_with_422(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let (dm, a, _b) = core.open_dm("dora", "ed").await;
    let elsewhere = core.say(a, dm, "ailleurs").await.body["id"].clone();
    for target in [elsewhere, json!(Uuid::now_v7()), json!("pas-un-uuid")] {
        let r = post(
            &core,
            k.a,
            k.conv,
            json!({ "content": "x", "reply_to_id": target }),
        )
        .await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.body);
        assert_eq!(code(&r), "validation_failed");
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn an_erased_target_is_refused_then_read_without_content(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m1 = core.say(k.b, k.conv, "un").await.body["id"].clone();
    let m2 = core.say(k.b, k.conv, "deux").await.body["id"].clone();
    let r1 = post(
        &core,
        k.a,
        k.conv,
        json!({ "content": "r1", "reply_to_id": m1 }),
    )
    .await;
    let r2 = post(
        &core,
        k.a,
        k.conv,
        json!({ "content": "r2", "reply_to_id": m2 }),
    )
    .await;
    assert_eq!(r1.status, StatusCode::CREATED);
    assert_eq!(r2.status, StatusCode::CREATED);
    let path = |id: &Value| {
        format!(
            "/conversations/{}/messages/{}",
            k.conv,
            id.as_str().unwrap()
        )
    };
    let d = core.call("DELETE", &path(&m1), k.b, None).await;
    assert_eq!(d.status, StatusCode::NO_CONTENT);
    let d = core
        .call("POST", &format!("{}/removal", path(&m2)), k.a, None)
        .await;
    assert_eq!(d.status, StatusCode::NO_CONTENT, "{:?}", d.body);
    for (target, err) in [(&m1, "message_deleted"), (&m2, "message_removed")] {
        let r = post(
            &core,
            k.a,
            k.conv,
            json!({ "content": "x", "reply_to_id": target }),
        )
        .await;
        assert_eq!(r.status, StatusCode::CONFLICT, "{:?}", r.body);
        assert_eq!(code(&r), err);
    }
    let h = core
        .get(&format!("/conversations/{}/messages", k.conv), k.a)
        .await;
    let by_id = |id: &Value| {
        h.body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == *id)
            .unwrap()
            .clone()
    };
    for (reply, state) in [(&r1.body["id"], "deleted"), (&r2.body["id"], "removed")] {
        let m = by_id(reply);
        assert_eq!(m["reply_to"]["state"], json!(state));
        assert!(m["reply_to"]["content"].is_null());
    }
    let ch = core
        .get(
            &format!("/conversations/{}/changes?after_seq=0", k.conv),
            k.a,
        )
        .await;
    assert_eq!(ch.status, StatusCode::OK, "{:?}", ch.body);
    let changed = ch.body["messages"].as_array().unwrap();
    let m = changed.iter().find(|m| m["id"] == r1.body["id"]).unwrap();
    assert_eq!(m["reply_to"]["state"], json!("deleted"));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn pins_carry_reply_to(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.b, k.conv, "cible").await.body["id"].clone();
    let r = post(
        &core,
        k.a,
        k.conv,
        json!({ "content": "r", "reply_to_id": m }),
    )
    .await;
    let path = format!(
        "/conversations/{}/messages/{}/pin",
        k.conv,
        r.body["id"].as_str().unwrap()
    );
    let p = core.call("PUT", &path, k.a, None).await;
    assert_eq!(p.status, StatusCode::OK, "{:?}", p.body);
    let pins = core
        .get(&format!("/conversations/{}/pins", k.conv), k.a)
        .await;
    assert_eq!(pins.body["messages"][0]["reply_to"]["id"], m);
    assert!(pins.body["messages"][0]["mentions"].is_object());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn an_edit_keeps_the_reply_target(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m1 = core.say(k.b, k.conv, "un").await.body["id"].clone();
    let m2 = core.say(k.b, k.conv, "deux").await.body["id"].clone();
    let r = post(
        &core,
        k.a,
        k.conv,
        json!({ "content": "r", "reply_to_id": m1 }),
    )
    .await;
    let id = r.body["id"].as_str().unwrap();
    let e = core
        .call(
            "PATCH",
            &format!("/conversations/{}/messages/{id}", k.conv),
            k.a,
            Some(json!({ "content": "r2", "reply_to_id": m2 })),
        )
        .await;
    assert_eq!(e.status, StatusCode::OK, "{:?}", e.body);
    assert_eq!(e.body["reply_to"]["id"], m1);
    assert_eq!(e.body["state"], json!("edited"));
}
