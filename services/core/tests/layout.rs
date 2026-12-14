//! Tests d'intégration de `core` : organisation et personnalisation du serveur (E04-REQ-14,
//! E04-REQ-31 à E04-REQ-44).

mod support;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

fn uid(v: &Value) -> Uuid {
    v.as_str().unwrap().parse().unwrap()
}

fn types(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .map(|f| f["type"].as_str().unwrap().to_owned())
        .collect()
}

fn code(r: &Reply) -> (StatusCode, Option<&str>) {
    (r.status, r.body["code"].as_str())
}

async fn category(core: &Core, user: Uuid, space: Uuid, name: &str) -> Reply {
    core.call(
        "POST",
        &format!("/servers/{space}/categories"),
        user,
        Some(json!({ "name": name })),
    )
    .await
}

async fn channel(core: &Core, user: Uuid, space: Uuid, name: &str, cat: Option<Uuid>) -> Reply {
    core.call(
        "POST",
        &format!("/servers/{space}/channels"),
        user,
        Some(json!({ "name": name, "category_id": cat })),
    )
    .await
}

async fn layout(core: &Core, user: Uuid, space: Uuid) -> Value {
    core.get(&format!("/servers/{space}/channels"), user)
        .await
        .body["layout"]
        .clone()
}

fn names(layout: &Value, list: &str) -> Vec<String> {
    layout[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap().to_owned())
        .collect()
}

async fn released(core: &Core) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'core.file.released' ORDER BY created_at, id",
    )
    .fetch_all(&core.pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn creating_a_category_then_a_channel_appends_and_notifies(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = category(&core, t.a, t.space, "  Jeux ").await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(r.body["name"], json!("Jeux"));
    assert_eq!(r.body["position"], json!(0));
    let cat = uid(&r.body["category_id"]);
    let r = channel(&core, t.a, t.space, "chat", Some(cat)).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(r.body["category_id"], json!(cat));
    assert_eq!(r.body["position"], json!(0));
    let r = channel(&core, t.a, t.space, "autre", Some(cat)).await;
    assert_eq!(r.body["position"], json!(1));
    let r = channel(&core, t.a, t.space, "libre", None).await;
    assert_eq!(r.body["position"], json!(1));
    for user in [t.a, t.b, t.c] {
        let got = frames.drain(user).await;
        assert_eq!(types(&got), ["server.layout.updated"; 4]);
        assert_eq!(
            got[3]["data"]["layout"]["channels"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
    }
    // Renommage.
    let r = core
        .call(
            "PATCH",
            &format!("/servers/{}/categories/{cat}", t.space),
            t.a,
            Some(json!({ "name": "Autres" })),
        )
        .await;
    assert_eq!(
        (r.status, &r.body["name"]),
        (StatusCode::OK, &json!("Autres"))
    );
    let r = core
        .call(
            "PATCH",
            &format!("/servers/{}/channels/{}", t.space, t.conv),
            t.a,
            Some(json!({ "name": "accueil" })),
        )
        .await;
    assert_eq!(
        (r.status, &r.body["name"]),
        (StatusCode::OK, &json!("accueil"))
    );
    assert_eq!(
        types(&frames.drain(t.c).await),
        ["server.layout.updated"; 2]
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn layout_names_are_checked(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    for bad in ["   ", "", "a\nb", "x\u{7}", &"a".repeat(101)] {
        let r = category(&core, t.a, t.space, bad).await;
        assert_eq!(
            code(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
        );
        let r = channel(&core, t.a, t.space, bad, None).await;
        assert_eq!(
            code(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
        );
    }
    assert_eq!(
        category(&core, t.a, t.space, &"é".repeat(100)).await.status,
        StatusCode::CREATED
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_category_of_another_server_is_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let other = core
        .call("POST", "/servers", t.a, Some(json!({ "name": "Autre" })))
        .await;
    let other = uid(&other.body["space_id"]);
    let foreign = uid(&category(&core, t.a, other, "etrangere").await.body["category_id"]);
    let r = channel(&core, t.a, t.space, "x", Some(foreign)).await;
    assert_eq!(
        code(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
    );
    let mut body = layout(&core, t.a, t.space).await;
    body["categories"] = json!([foreign]);
    let channels = body["channels"].clone();
    let r = core
        .call(
            "PUT",
            &format!("/servers/{}/layout", t.space),
            t.a,
            Some(json!({ "categories": [foreign], "channels": channels })),
        )
        .await;
    assert_eq!(code(&r), (StatusCode::CONFLICT, Some("layout_outdated")));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_full_layout_put_rewrites_positions(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let c1 = uid(&category(&core, t.a, t.space, "c1").await.body["category_id"]);
    let c2 = uid(&category(&core, t.a, t.space, "c2").await.body["category_id"]);
    let x = uid(&channel(&core, t.a, t.space, "x", Some(c1)).await.body["conversation_id"]);
    let y = uid(&channel(&core, t.a, t.space, "y", Some(c1)).await.body["conversation_id"]);
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = core
        .call(
            "PUT",
            &format!("/servers/{}/layout", t.space),
            t.a,
            Some(json!({
                "categories": [c2, c1],
                "channels": [
                    { "conversation_id": y, "category_id": c1 },
                    { "conversation_id": x, "category_id": c1 },
                    { "conversation_id": t.conv, "category_id": c2 },
                ],
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let cats = r.body["categories"].as_array().unwrap();
    assert_eq!(
        (cats[0]["category_id"].clone(), cats[0]["position"].clone()),
        (json!(c2), json!(0))
    );
    assert_eq!(cats[1]["position"], json!(1));
    let ch: Vec<(Value, i64)> = r.body["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["conversation_id"].clone(),
                c["position"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(ch, [(json!(t.conv), 0), (json!(y), 0), (json!(x), 1)]);
    for user in [t.a, t.b, t.c] {
        assert_eq!(types(&frames.drain(user).await), ["server.layout.updated"]);
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_stale_layout_changes_nothing(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let cat = uid(&category(&core, t.a, t.space, "c").await.body["category_id"]);
    let x = uid(&channel(&core, t.a, t.space, "x", None).await.body["conversation_id"]);
    let before = layout(&core, t.a, t.space).await;
    let stranger = Uuid::now_v7();
    let path = format!("/servers/{}/layout", t.space);
    let bodies = [
        json!({ "categories": [cat], "channels": [{ "conversation_id": x, "category_id": null }] }),
        json!({ "categories": [], "channels": [
            { "conversation_id": t.conv, "category_id": null },
            { "conversation_id": x, "category_id": null }] }),
        json!({ "categories": [cat, cat], "channels": [
            { "conversation_id": t.conv, "category_id": null },
            { "conversation_id": x, "category_id": null }] }),
        json!({ "categories": [cat], "channels": [
            { "conversation_id": t.conv, "category_id": null },
            { "conversation_id": t.conv, "category_id": null },
            { "conversation_id": x, "category_id": null }] }),
        json!({ "categories": [cat], "channels": [
            { "conversation_id": t.conv, "category_id": null },
            { "conversation_id": x, "category_id": null },
            { "conversation_id": stranger, "category_id": null }] }),
        json!({ "categories": [cat], "channels": [
            { "conversation_id": t.conv, "category_id": stranger },
            { "conversation_id": x, "category_id": null }] }),
    ];
    for body in bodies {
        let r = core.call("PUT", &path, t.a, Some(body)).await;
        assert_eq!(code(&r), (StatusCode::CONFLICT, Some("layout_outdated")));
    }
    let r = core
        .call("PUT", &path, t.a, Some(json!({ "categories": 3 })))
        .await;
    assert_eq!(
        code(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
    );
    assert_eq!(layout(&core, t.a, t.space).await, before);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleting_a_category_moves_its_channels_to_the_end(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let c1 = uid(&category(&core, t.a, t.space, "c1").await.body["category_id"]);
    let c2 = uid(&category(&core, t.a, t.space, "c2").await.body["category_id"]);
    channel(&core, t.a, t.space, "libre", None).await;
    channel(&core, t.a, t.space, "x", Some(c1)).await;
    channel(&core, t.a, t.space, "y", Some(c1)).await;
    let mut frames = core.frames(&[t.a, t.b]).await;
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{}/categories/{c1}", t.space),
            t.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let l = layout(&core, t.a, t.space).await;
    assert_eq!(names(&l, "channels"), ["général", "libre", "x", "y"]);
    let pos: Vec<i64> = l["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["position"].as_i64().unwrap())
        .collect();
    assert_eq!(pos, [0, 1, 2, 3]);
    assert!(
        l["channels"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["category_id"].is_null())
    );
    assert_eq!(l["categories"][0]["category_id"], json!(c2));
    assert_eq!(l["categories"][0]["position"], json!(0));
    assert_eq!(types(&frames.drain(t.b).await), ["server.layout.updated"]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleting_a_channel_erases_its_traces(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let keep = uid(&channel(&core, t.a, t.space, "garde", None).await.body["conversation_id"]);
    assert_eq!(
        core.say(t.a, t.conv, "un").await.status,
        StatusCode::CREATED
    );
    assert_eq!(
        core.say(t.b, t.conv, "deux").await.status,
        StatusCode::CREATED
    );
    let r = core
        .call(
            "PUT",
            &format!("/conversations/{}/read-marker", t.conv),
            t.b,
            Some(json!({ "seq": 2 })),
        )
        .await;
    assert!(r.status.is_success(), "{:?}", r.body);
    assert_eq!(core.count("SELECT count(*) FROM read_markers").await, 1);
    let mut frames = core.frames(&[t.a, t.c]).await;
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{}/channels/{}", t.space, t.conv),
            t.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.count("SELECT count(*) FROM messages").await, 0);
    assert_eq!(core.count("SELECT count(*) FROM read_markers").await, 0);
    assert_eq!(
        core.count(&*Box::leak(
            format!("SELECT count(*) FROM conversations WHERE id = '{}'", t.conv).into_boxed_str()
        ))
        .await,
        0
    );
    let l = layout(&core, t.a, t.space).await;
    assert_eq!(names(&l, "channels"), ["garde"]);
    assert_eq!(l["channels"][0]["position"], json!(0));
    assert_eq!(l["channels"][0]["conversation_id"], json!(keep));
    assert_eq!(types(&frames.drain(t.c).await), ["server.layout.updated"]);
    // Un second appel : le salon n'existe plus.
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{}/channels/{}", t.space, t.conv),
            t.a,
            None,
        )
        .await;
    assert_eq!(code(&r), (StatusCode::NOT_FOUND, Some("not_found")));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_last_channel_may_go(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{}/channels/{}", t.space, t.conv),
            t.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = core
        .get(&format!("/servers/{}/channels", t.space), t.a)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["layout"]["channels"], json!([]));
    assert_eq!(
        core.get(&format!("/spaces/{}", t.space), t.b).await.status,
        StatusCode::OK
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deletion_and_sends_race_without_a_500(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    for round in 0..20 {
        let conv = uid(&channel(&core, t.a, t.space, "course", None).await.body["conversation_id"]);
        let path = format!("/servers/{}/channels/{conv}", t.space);
        let (del, s1, s2) = tokio::join!(
            core.call("DELETE", &path, t.a, None),
            core.say(t.b, conv, "x"),
            core.say(t.c, conv, "y"),
        );
        for s in [&s1, &s2] {
            assert!(
                matches!(s.status, StatusCode::CREATED | StatusCode::NOT_FOUND),
                "tour {round} : {:?}",
                s.body
            );
        }
        assert_eq!(del.status, StatusCode::NO_CONTENT, "tour {round}");
        let left: i64 =
            sqlx::query_scalar("SELECT count(*) FROM messages WHERE conversation_id = $1")
                .bind(conv)
                .fetch_one(&core.pool)
                .await
                .unwrap();
        assert_eq!(left, 0, "tour {round}");
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn ids_of_another_server_answer_not_found(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let other = core
        .call("POST", "/servers", t.a, Some(json!({ "name": "Autre" })))
        .await;
    let other = uid(&other.body["space_id"]);
    let foreign_cat = uid(&category(&core, t.a, other, "etrangere").await.body["category_id"]);
    let foreign_chan =
        uid(&channel(&core, t.a, other, "etranger", None).await.body["conversation_id"]);
    let s = t.space;
    let calls = [
        (
            "PATCH",
            format!("/servers/{s}/categories/{foreign_cat}"),
            Some(json!({ "name": "x" })),
        ),
        (
            "DELETE",
            format!("/servers/{s}/categories/{foreign_cat}"),
            None,
        ),
        (
            "PATCH",
            format!("/servers/{s}/channels/{foreign_chan}"),
            Some(json!({ "name": "x" })),
        ),
        (
            "DELETE",
            format!("/servers/{s}/channels/{foreign_chan}"),
            None,
        ),
    ];
    for (method, path, body) in calls {
        let r = core.call(method, &path, t.a, body).await;
        assert_eq!(
            code(&r),
            (StatusCode::NOT_FOUND, Some("not_found")),
            "{method} {path}"
        );
    }
    assert_eq!(
        layout(&core, t.a, other).await["channels"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        layout(&core, t.a, other).await["categories"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn renames_check_the_names_too(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let cat = uid(&category(&core, t.a, t.space, "c").await.body["category_id"]);
    let s = t.space;
    for bad in ["   ", "", "a\nb", "x\u{7}", &"a".repeat(101)] {
        for path in [
            format!("/servers/{s}/categories/{cat}"),
            format!("/servers/{s}/channels/{}", t.conv),
        ] {
            let r = core
                .call("PATCH", &path, t.a, Some(json!({ "name": bad })))
                .await;
            assert_eq!(
                code(&r),
                (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
                "{path}"
            );
        }
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn removing_an_image_releases_the_file(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let path = format!("/spaces/{}", t.space);
    let file = Uuid::now_v7();
    let r = core
        .call("PATCH", &path, t.a, Some(json!({ "icon_file_id": file })))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = core
        .call("PATCH", &path, t.a, Some(json!({ "icon_file_id": null })))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["icon_file_id"], Value::Null);
    for user in [t.a, t.b, t.c] {
        assert_eq!(types(&frames.drain(user).await), ["space.updated"]);
    }
    assert_eq!(
        released(&core).await,
        [json!({ "file_id": file, "owner_id": t.space })]
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_channel_of_another_server_makes_the_layout_stale(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let other = core
        .call("POST", "/servers", t.a, Some(json!({ "name": "Autre" })))
        .await;
    let other = uid(&other.body["space_id"]);
    let foreign = uid(&channel(&core, t.a, other, "etranger", None).await.body["conversation_id"]);
    let before = layout(&core, t.a, t.space).await;
    let before_other = layout(&core, t.a, other).await;
    let r = core
        .call(
            "PUT",
            &format!("/servers/{}/layout", t.space),
            t.a,
            Some(json!({ "categories": [], "channels": [
                { "conversation_id": t.conv, "category_id": null },
                { "conversation_id": foreign, "category_id": null }] })),
        )
        .await;
    assert_eq!(code(&r), (StatusCode::CONFLICT, Some("layout_outdated")));
    assert_eq!(layout(&core, t.a, t.space).await, before);
    assert_eq!(layout(&core, t.a, other).await, before_other);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_layout_is_capped(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    sqlx::query(
        "WITH c AS (INSERT INTO conversations (id, kind, space_id) \
                    SELECT gen_random_uuid(), 'channel', $1 FROM generate_series(1, 99) RETURNING id) \
         INSERT INTO channels (conversation_id, category_id, name, position) \
         SELECT id, NULL, 'n', (row_number() OVER ())::int FROM c",
    )
    .bind(t.space)
    .execute(&core.pool)
    .await
    .unwrap();
    let r = channel(&core, t.a, t.space, "de trop", None).await;
    assert_eq!(code(&r), (StatusCode::CONFLICT, Some("layout_full")));
    sqlx::query(
        "INSERT INTO categories (id, space_id, name, position) \
         SELECT gen_random_uuid(), $1, 'c', g FROM generate_series(0, 49) g",
    )
    .bind(t.space)
    .execute(&core.pool)
    .await
    .unwrap();
    let r = category(&core, t.a, t.space, "de trop").await;
    assert_eq!(code(&r), (StatusCode::CONFLICT, Some("layout_full")));
    assert_eq!(core.count("SELECT count(*) FROM categories").await, 50);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_owner_sets_name_and_images_and_the_old_file_is_released(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let (f1, f2) = (Uuid::now_v7(), Uuid::now_v7());
    let path = format!("/spaces/{}", t.space);
    let r = core
        .call(
            "PATCH",
            &path,
            t.a,
            Some(json!({ "name": "Neuf", "icon_file_id": f1 })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["name"], json!("Neuf"));
    for user in [t.a, t.b, t.c] {
        assert_eq!(types(&frames.drain(user).await), ["space.updated"]);
    }
    assert!(released(&core).await.is_empty());
    let r = core
        .call("PATCH", &path, t.a, Some(json!({ "icon_file_id": f2 })))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        released(&core).await,
        [json!({ "file_id": f1, "owner_id": t.space })]
    );
    let r = core
        .call("PATCH", &path, t.a, Some(json!({ "name": null })))
        .await;
    assert_eq!(
        code(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
    );
    let r = core
        .call(
            "POST",
            &format!("{path}/image-upload-tickets"),
            t.a,
            Some(json!({ "slot": "icon" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_plain_member_is_refused_every_owner_action(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let cat = uid(&category(&core, t.a, t.space, "c").await.body["category_id"]);
    let s = t.space;
    let l = layout(&core, t.a, s).await;
    let calls: Vec<(&str, String, Option<Value>)> = vec![
        (
            "POST",
            format!("/servers/{s}/categories"),
            Some(json!({ "name": "x" })),
        ),
        (
            "PATCH",
            format!("/servers/{s}/categories/{cat}"),
            Some(json!({ "name": "x" })),
        ),
        ("DELETE", format!("/servers/{s}/categories/{cat}"), None),
        (
            "POST",
            format!("/servers/{s}/channels"),
            Some(json!({ "name": "x", "category_id": null })),
        ),
        (
            "PATCH",
            format!("/servers/{s}/channels/{}", t.conv),
            Some(json!({ "name": "x" })),
        ),
        ("DELETE", format!("/servers/{s}/channels/{}", t.conv), None),
        (
            "PUT",
            format!("/servers/{s}/layout"),
            Some(json!({ "categories": l["categories"], "channels": [] })),
        ),
        ("DELETE", format!("/servers/{s}"), None),
        (
            "PATCH",
            format!("/spaces/{s}"),
            Some(json!({ "name": "x" })),
        ),
        (
            "POST",
            format!("/spaces/{s}/image-upload-tickets"),
            Some(json!({ "slot": "icon" })),
        ),
    ];
    for (method, path, body) in calls {
        let r = core.call(method, &path, t.b, body).await;
        assert_eq!(
            code(&r),
            (StatusCode::FORBIDDEN, Some("permission_denied")),
            "{method} {path}"
        );
    }
    assert_eq!(
        layout(&core, t.a, s).await["categories"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_non_member_gets_not_found_on_every_route(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let cat = uid(&category(&core, t.a, t.space, "c").await.body["category_id"]);
    let s = t.space;
    let calls: Vec<(&str, String, Option<Value>)> = vec![
        (
            "POST",
            format!("/servers/{s}/categories"),
            Some(json!({ "name": "x" })),
        ),
        (
            "PATCH",
            format!("/servers/{s}/categories/{cat}"),
            Some(json!({ "name": "x" })),
        ),
        ("DELETE", format!("/servers/{s}/categories/{cat}"), None),
        (
            "POST",
            format!("/servers/{s}/channels"),
            Some(json!({ "name": "x", "category_id": null })),
        ),
        (
            "PATCH",
            format!("/servers/{s}/channels/{}", t.conv),
            Some(json!({ "name": "x" })),
        ),
        ("DELETE", format!("/servers/{s}/channels/{}", t.conv), None),
        (
            "PUT",
            format!("/servers/{s}/layout"),
            Some(json!({ "categories": [], "channels": [] })),
        ),
        ("DELETE", format!("/servers/{s}"), None),
        ("DELETE", format!("/servers/{}", Uuid::now_v7()), None),
    ];
    for (method, path, body) in calls {
        let r = core.call(method, &path, t.t, body).await;
        assert_eq!(
            code(&r),
            (StatusCode::NOT_FOUND, Some("not_found")),
            "{method} {path}"
        );
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleting_a_server_leaves_no_orphan_and_keeps_the_audit(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let (icon, back) = (Uuid::now_v7(), Uuid::now_v7());
    core.call(
        "PATCH",
        &format!("/spaces/{}", t.space),
        t.a,
        Some(json!({ "icon_file_id": icon, "background_file_id": back })),
    )
    .await;
    let cat = uid(&category(&core, t.a, t.space, "c").await.body["category_id"]);
    channel(&core, t.a, t.space, "x", Some(cat)).await;
    core.say(t.a, t.conv, "salut").await;
    core.call(
        "PUT",
        &format!("/conversations/{}/read-marker", t.conv),
        t.b,
        Some(json!({ "seq": 1 })),
    )
    .await;
    sqlx::query("INSERT INTO invites (code, space_id, creator_id) VALUES ('abcdefghijkl', $1, $2)")
        .bind(t.space)
        .bind(t.a)
        .execute(&core.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO audit_log (id, space_id, actor_kind, actor_id, action) VALUES ($1, $2, 'user', $3, 'message.removed')",
    )
    .bind(Uuid::now_v7())
    .bind(t.space)
    .bind(t.a)
    .execute(&core.pool)
    .await
    .unwrap();
    let audit_before = core.count("SELECT count(*) FROM audit_log").await;
    let released_before = released(&core).await.len();
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = core
        .call("DELETE", &format!("/servers/{}", t.space), t.a, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    for user in [t.a, t.b, t.c] {
        let got = frames.drain(user).await;
        assert_eq!(types(&got), ["space.removed"]);
        assert_eq!(got[0]["data"]["space_id"], json!(t.space));
    }
    for table in [
        "spaces",
        "servers",
        "members",
        "categories",
        "channels",
        "conversations",
        "messages",
        "read_markers",
        "invites",
        "latency_samples",
    ] {
        let sql: &'static str = Box::leak(format!("SELECT count(*) FROM {table}").into_boxed_str());
        assert_eq!(core.count(sql).await, 0, "{table}");
    }
    assert_eq!(
        core.count("SELECT count(*) FROM audit_log").await,
        audit_before
    );
    let out = released(&core).await;
    assert_eq!(out.len() - released_before, 2);
    assert!(out.contains(&json!({ "file_id": icon, "owner_id": t.space })));
    assert!(out.contains(&json!({ "file_id": back, "owner_id": t.space })));
    let r = core.get(&format!("/spaces/{}", t.space), t.a).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}
