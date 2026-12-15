//! Tests d'intégration de `core` : mentions (E06-REQ-08, 25 à 33, INV-1, INV-2, INV-7).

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

async fn post(core: &Core, user: Uuid, conv: Uuid, content: &str) -> Reply {
    let t = token(7, KID, "messagerie", user, now() + 900);
    core.send(
        Request::builder()
            .method("POST")
            .uri(format!("/conversations/{conv}/messages"))
            .header(header::COOKIE, format!("access_token={t}"))
            .header("Idempotency-Key", Uuid::now_v7().to_string())
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "content": content }).to_string()))
            .unwrap(),
    )
    .await
}

fn id(v: &Value) -> Uuid {
    v.as_str().unwrap().parse().unwrap()
}

async fn role(core: &Core, user: Uuid, space: Uuid, name: &str, perms: Value) -> Uuid {
    let r = core
        .call(
            "POST",
            &format!("/servers/{space}/roles"),
            user,
            Some(json!({ "name": name, "permissions": perms })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    id(&r.body["role_id"])
}

async fn give(core: &Core, actor: Uuid, space: Uuid, target: Uuid, roles: &[Uuid]) {
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{space}/members/{target}/roles"),
            actor,
            Some(json!({ "role_ids": roles })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}

async fn own(core: &Core, actor: Uuid, space: Uuid, target: Uuid, perms: Value) -> Reply {
    core.call(
        "PUT",
        &format!("/spaces/{space}/members/{target}/permissions"),
        actor,
        Some(json!({ "permissions": perms })),
    )
    .await
}

fn mentions(r: &Reply) -> &Value {
    assert!(r.status.is_success(), "{:?}", r.body);
    &r.body["mentions"]
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_private_channel_keeps_readers_only(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let modo = role(&core, k.a, k.space, "modo", json!([])).await;
    give(&core, k.a, k.space, k.b, &[modo]).await;
    let r = core
        .call(
            "PUT",
            &format!("/servers/{}/channels/{}/access", k.space, k.conv),
            k.a,
            Some(json!({ "private": true, "role_ids": [modo] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let unknown = Uuid::now_v7();
    let r = post(
        &core,
        k.a,
        k.conv,
        &format!("<@{}> <@{}> <@{unknown}>", k.b, k.c),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(mentions(&r)["user_ids"], json!([k.b]));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_dm_keeps_its_two_participants_and_no_group_target(pool: PgPool) {
    let core = Core::new(pool).await;
    let (dm, a, b) = core.open_dm("dora", "ed").await;
    let t = core.user("tina").await;
    let r = post(&core, a, dm, &format!("<@{b}> <@{t}>")).await;
    assert_eq!(mentions(&r)["user_ids"], json!([b]));
    let r = post(&core, a, dm, &format!("@everyone <@&{}>", Uuid::now_v7())).await;
    assert_eq!(
        *mentions(&r),
        json!({ "user_ids": [], "role_ids": [], "everyone": false })
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn roles_and_everyone_follow_the_right_in_a_channel(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let modo = role(&core, k.a, k.space, "modo", json!([])).await;
    let loud = role(&core, k.a, k.space, "loud", json!(["mention_everyone"])).await;
    give(&core, k.a, k.space, k.b, &[loud]).await;
    let other = core
        .call("POST", "/servers", k.a, Some(json!({ "name": "Autre" })))
        .await;
    let foreign = role(&core, k.a, id(&other.body["space_id"]), "x", json!([])).await;
    let text = format!("<@&{modo}> <@&{foreign}> @everyone");
    let r = post(&core, k.b, k.conv, &text).await;
    assert_eq!(mentions(&r)["role_ids"], json!([modo]));
    assert_eq!(mentions(&r)["everyone"], json!(true));
    // C sans le droit : texte, sans erreur.
    let r = post(&core, k.c, k.conv, &text).await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(mentions(&r)["role_ids"], json!([]));
    assert_eq!(mentions(&r)["everyone"], json!(false));
    assert_eq!(r.body["content"], json!(text));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_group_member_with_the_own_right_reaches_everyone_not_roles(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let r = post(&core, g.b, g.conv, "@everyone").await;
    assert_eq!(mentions(&r)["everyone"], json!(false));
    let r = own(&core, g.a, g.space, g.b, json!(["mention_everyone"])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let r = post(
        &core,
        g.b,
        g.conv,
        &format!("@everyone <@&{}> <@{}>", Uuid::now_v7(), g.c),
    )
    .await;
    assert_eq!(mentions(&r)["everyone"], json!(true));
    assert_eq!(mentions(&r)["role_ids"], json!([]));
    assert_eq!(mentions(&r)["user_ids"], json!([g.c]));
    let r = own(&core, g.a, g.space, g.b, json!(["fly"])).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_target_cap_counts_retained_distinct_targets(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let mut roles = vec![];
    for i in 0..21 {
        roles.push(role(&core, k.a, k.space, &format!("r{i}"), json!([])).await);
    }
    let tokens = |n: usize| {
        roles[..n]
            .iter()
            .map(|r| format!("<@&{r}>"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let r = post(&core, k.a, k.conv, &tokens(21)).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.body);
    assert_eq!(r.body["code"], json!("validation_failed"));
    assert!(r.body.to_string().contains("content"));
    let r = post(&core, k.a, k.conv, &tokens(20)).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    // 21 jetons dont 2 doublons : 19 cibles distinctes.
    let text = format!("{} {} {}", tokens(19), tokens(2), tokens(1));
    let r = post(&core, k.a, k.conv, &text).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    // PATCH : 21 cibles refusées.
    let m = r.body["id"].as_str().unwrap();
    let e = core
        .call(
            "PATCH",
            &format!("/conversations/{}/messages/{m}", k.conv),
            k.a,
            Some(json!({ "content": tokens(21) })),
        )
        .await;
    assert_eq!(e.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", e.body);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn code_hides_tokens_and_text_after_a_span_counts(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let r = post(
        &core,
        k.a,
        k.conv,
        &format!("`<@{}>` ```\n<@{}>\n```", k.b, k.b),
    )
    .await;
    assert_eq!(mentions(&r)["user_ids"], json!([]));
    let r = post(&core, k.a, k.conv, &format!("`<@{}>` <@{}>", k.b, k.c)).await;
    assert_eq!(mentions(&r)["user_ids"], json!([k.c]));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn an_edit_recomputes_mentions(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let r = post(&core, k.a, k.conv, &format!("<@{}>", k.b)).await;
    assert_eq!(mentions(&r)["user_ids"], json!([k.b]));
    let path = format!(
        "/conversations/{}/messages/{}",
        k.conv,
        r.body["id"].as_str().unwrap()
    );
    let e = core
        .call("PATCH", &path, k.a, Some(json!({ "content": "plus rien" })))
        .await;
    assert_eq!(e.body["mentions"]["user_ids"], json!([]));
    let e = core
        .call("PATCH", &path, k.a, Some(json!({ "content": "@everyone" })))
        .await;
    assert_eq!(e.body["mentions"]["everyone"], json!(true));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_new_right_lives_in_roles_and_defaults(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let spaces = core.get("/spaces", k.b).await;
    assert_eq!(
        spaces.body["spaces"][0]["my_permissions"],
        json!(["invite_members"])
    );
    let loud = role(&core, k.a, k.space, "loud", json!(["mention_everyone"])).await;
    give(&core, k.a, k.space, k.b, &[loud]).await;
    let spaces = core.get("/spaces", k.b).await;
    assert_eq!(
        spaces.body["spaces"][0]["my_permissions"],
        json!(["invite_members", "mention_everyone"])
    );
    let owner = core.get("/spaces", k.a).await;
    assert!(
        owner.body["spaces"][0]["my_permissions"]
            .as_array()
            .unwrap()
            .contains(&json!("mention_everyone"))
    );
    let defaults: Vec<String> = sqlx::query_scalar("SELECT default_permissions FROM servers")
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(defaults, vec!["invite_members".to_owned()]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleting_or_removing_a_message_clears_its_mentions(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m1 = post(&core, k.a, k.conv, &format!("<@{}> @everyone", k.b)).await;
    let m2 = post(&core, k.b, k.conv, &format!("<@{}>", k.c)).await;
    let p1 = format!(
        "/conversations/{}/messages/{}",
        k.conv,
        m1.body["id"].as_str().unwrap()
    );
    let p2 = format!(
        "/conversations/{}/messages/{}",
        k.conv,
        m2.body["id"].as_str().unwrap()
    );
    assert_eq!(
        core.call("DELETE", &p1, k.a, None).await.status,
        StatusCode::NO_CONTENT
    );
    let r = core.call("POST", &format!("{p2}/removal"), k.a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.body);
    let h = core
        .get(&format!("/conversations/{}/messages", k.conv), k.a)
        .await;
    for m in h.body["messages"].as_array().unwrap() {
        assert_eq!(
            m["mentions"],
            json!({ "user_ids": [], "role_ids": [], "everyone": false })
        );
    }
    assert_eq!(
        core.count("SELECT count(*) FROM messages WHERE cardinality(mention_user_ids) > 0 OR mention_everyone")
            .await,
        0
    );
}
