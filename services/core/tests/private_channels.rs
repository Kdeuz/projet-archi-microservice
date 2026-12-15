//! Tests d'intégration de `core` : salons privés (E05-REQ-26 à 32, 66 ; INV-1, INV-2, INV-8).
//! A propriétaire ; B porteur de « modo » ; C sans rôle ; « staff » est le salon du serveur.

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

fn missing() -> (StatusCode, Option<&'static str>) {
    (StatusCode::NOT_FOUND, Some("not_found"))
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

async fn give(core: &Core, actor: Uuid, space: Uuid, target: Uuid, roles: &[Uuid]) -> Reply {
    core.call(
        "PUT",
        &format!("/spaces/{space}/members/{target}/roles"),
        actor,
        Some(json!({ "role_ids": roles })),
    )
    .await
}

async fn access(core: &Core, user: Uuid, k: &Club, body: Value) -> Reply {
    core.call(
        "PUT",
        &format!("/servers/{}/channels/{}/access", k.space, k.conv),
        user,
        Some(body),
    )
    .await
}

/// « modo » donné à B, « staff » réservé à « modo » ; les trames de mise en place sont écartées.
async fn setup(core: &Core) -> (Club, Uuid) {
    let k = club(core).await;
    let modo = role(core, k.a, k.space, "modo", json!([])).await;
    assert_eq!(
        give(core, k.a, k.space, k.b, &[modo]).await.status,
        StatusCode::OK
    );
    let r = access(
        core,
        k.a,
        &k,
        json!({ "private": true, "role_ids": [modo] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    (k, modo)
}

fn types(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .map(|f| f["type"].as_str().unwrap().to_owned())
        .collect()
}

fn layout_has(frame: &Value, conv: Uuid) -> bool {
    frame["data"]["layout"]["channels"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| id(&c["conversation_id"]) == conv)
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn owner_reserves_a_channel_and_the_change_is_audited(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let modo = role(&core, k.a, k.space, "modo", json!([])).await;
    let r = access(
        &core,
        k.a,
        &k,
        json!({ "private": true, "role_ids": [modo, modo] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["private"], json!(true));
    assert_eq!(r.body["role_ids"], json!([modo]));
    assert_eq!(id(&r.body["conversation_id"]), k.conv);
    let details: Value =
        sqlx::query_scalar("SELECT details FROM audit_log WHERE action = 'channel.access_changed'")
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!(
        details,
        json!({ "conversation_id": k.conv, "private": true, "role_ids": [modo] })
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn access_route_refuses_outsiders_non_owners_and_foreign_roles_without_writing(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let modo = role(&core, k.a, k.space, "modo", json!(["manage_roles"])).await;
    give(&core, k.a, k.space, k.b, &[modo]).await;
    // Un rôle d'un autre serveur.
    let r = core
        .call("POST", "/servers", k.a, Some(json!({ "name": "Autre" })))
        .await;
    let other = id(&r.body["space_id"]);
    let foreign = role(&core, k.a, other, "etranger", json!([])).await;

    let r = access(&core, k.t, &k, json!({ "private": true, "role_ids": [] })).await;
    assert_eq!(problem(&r), missing());
    let r = access(&core, k.b, &k, json!({ "private": true, "role_ids": [] })).await;
    assert_eq!(
        problem(&r),
        (StatusCode::FORBIDDEN, Some("permission_denied"))
    );
    for roles in [json!([foreign]), json!([Uuid::now_v7()])] {
        let r = access(
            &core,
            k.a,
            &k,
            json!({ "private": true, "role_ids": roles }),
        )
        .await;
        assert_eq!(
            problem(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
        );
        assert!(
            r.body["errors"].to_string().contains("role_ids"),
            "{:?}",
            r.body
        );
    }
    let r = access(&core, k.a, &k, json!({ "role_ids": [] })).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        core.count("SELECT count(*) FROM audit_log WHERE action = 'channel.access_changed'")
            .await,
        0
    );
    assert_eq!(
        core.count("SELECT count(*) FROM channels WHERE private")
            .await,
        0
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_carrier_writes_and_only_readers_get_the_message(pool: PgPool) {
    let core = Core::new(pool).await;
    let (k, _) = setup(&core).await;
    let mut frames = core.frames(&[k.a, k.b, k.c]).await;
    let r = core.say(k.b, k.conv, "salut").await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    for user in [k.a, k.b] {
        let f = frames.next(user).await;
        assert_eq!(f["type"], "message.created");
        assert_eq!(f["data"]["message"]["content"], "salut");
    }
    frames.none(k.a).await;
    frames.none(k.b).await;
    frames.none(k.c).await;
    assert_eq!(core.moderation.calls(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn without_access_every_route_answers_not_found_and_no_frame_leaks(pool: PgPool) {
    let core = Core::new(pool).await;
    let (k, _) = setup(&core).await;
    let m = core.say(k.a, k.conv, "secret").await;
    let mid = id(&m.body["id"]);
    let mut frames = core.frames(&[k.a, k.c]).await;
    let conv = k.conv;
    let c = k.c;
    let replies = [
        core.get(&format!("/conversations/{conv}/messages"), c)
            .await,
        core.get(&format!("/conversations/{conv}/changes?after_seq=0"), c)
            .await,
        core.say(c, conv, "intrus").await,
        core.call(
            "PATCH",
            &format!("/conversations/{conv}/messages/{mid}"),
            c,
            Some(json!({ "content": "x" })),
        )
        .await,
        core.call(
            "DELETE",
            &format!("/conversations/{conv}/messages/{mid}"),
            c,
            None,
        )
        .await,
        core.call(
            "PUT",
            &format!("/conversations/{conv}/read-marker"),
            c,
            Some(json!({ "seq": 1 })),
        )
        .await,
    ];
    for r in &replies {
        assert_eq!(problem(r), missing(), "{:?}", r.body);
    }
    // Saisie : A écrit, C ne voit rien ; C écrit, A ne voit rien.
    for user in [k.a, k.c] {
        core.nats
            .publish(
                "gateway.typing.started",
                json!({ "user_id": user, "conversation_id": conv })
                    .to_string()
                    .into(),
            )
            .await
            .unwrap();
    }
    frames.none(k.c).await;
    let got = frames.drain(k.a).await;
    assert!(
        got.iter()
            .all(|f| f["data"]["user_id"] != json!(c) && f["type"] != "message.created"),
        "{got:?}"
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_list_hides_a_channel_the_caller_does_not_read(pool: PgPool) {
    let core = Core::new(pool).await;
    let (k, _) = setup(&core).await;
    let r = core
        .get(&format!("/servers/{}/channels", k.space), k.c)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.body["layout"]["channels"].as_array().unwrap().is_empty());
    assert!(r.body["channels"].as_array().unwrap().is_empty());
    for user in [k.a, k.b] {
        let r = core
            .get(&format!("/servers/{}/channels", k.space), user)
            .await;
        assert_eq!(r.body["layout"]["channels"].as_array().unwrap().len(), 1);
        assert_eq!(r.body["channels"].as_array().unwrap().len(), 1);
        assert_eq!(r.body["layout"]["channels"][0]["private"], json!(true));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn losing_the_role_or_the_role_itself_removes_the_channel_from_the_layout(pool: PgPool) {
    let core = Core::new(pool).await;
    let (k, modo) = setup(&core).await;
    let mut frames = core.frames(&[k.a, k.b]).await;
    assert_eq!(
        give(&core, k.a, k.space, k.b, &[]).await.status,
        StatusCode::OK
    );
    let got = frames.drain(k.b).await;
    let last = got
        .iter()
        .rev()
        .find(|f| f["type"] == "server.layout.updated")
        .expect("organisation attendue");
    assert!(!layout_has(last, k.conv));
    // A la lit toujours.
    let got = frames.drain(k.a).await;
    assert!(layout_has(
        got.iter()
            .rev()
            .find(|f| f["type"] == "server.layout.updated")
            .unwrap(),
        k.conv
    ));

    give(&core, k.a, k.space, k.b, &[modo]).await;
    let got = frames.drain(k.b).await;
    assert!(layout_has(
        got.iter()
            .rev()
            .find(|f| f["type"] == "server.layout.updated")
            .unwrap(),
        k.conv
    ));
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{}/roles/{modo}", k.space),
            k.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.body);
    let got = frames.drain(k.b).await;
    assert!(types(&got).contains(&"server.layout.updated".to_owned()));
    assert!(!layout_has(
        got.iter()
            .rev()
            .find(|f| f["type"] == "server.layout.updated")
            .unwrap(),
        k.conv
    ));
    assert_eq!(core.count("SELECT count(*) FROM channel_roles").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn going_public_again_clears_roles_and_shows_the_channel_to_everyone(pool: PgPool) {
    let core = Core::new(pool).await;
    let (k, modo) = setup(&core).await;
    let mut frames = core.frames(&[k.c]).await;
    let r = access(
        &core,
        k.a,
        &k,
        json!({ "private": false, "role_ids": [modo] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["private"], json!(false));
    assert_eq!(r.body["role_ids"], json!([]));
    assert_eq!(core.count("SELECT count(*) FROM channel_roles").await, 0);
    let f = frames.next(k.c).await;
    assert_eq!(f["type"], "server.layout.updated");
    assert!(layout_has(&f, k.conv));
    let r = core
        .get(&format!("/conversations/{}/messages", k.conv), k.c)
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_private_channel_without_role_is_read_by_the_owner_alone(pool: PgPool) {
    let core = Core::new(pool).await;
    let (k, _) = setup(&core).await;
    let r = access(&core, k.a, &k, json!({ "private": true, "role_ids": [] })).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let history = format!("/conversations/{}/messages", k.conv);
    assert_eq!(core.get(&history, k.a).await.status, StatusCode::OK);
    assert_eq!(problem(&core.get(&history, k.b).await), missing());
    assert_eq!(problem(&core.get(&history, k.c).await), missing());
    assert_eq!(problem(&core.say(k.b, k.conv, "x").await), missing());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn access_changes_never_leak_a_message_to_a_member_who_lost_access(pool: PgPool) {
    let core = Core::new(pool).await;
    let (k, modo) = setup(&core).await;
    let mut frames = core.frames(&[k.b]).await;
    for round in 0..50 {
        let r = give(&core, k.a, k.space, k.b, &[modo]).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
        let (m1_text, b_text) = (format!("m1-{round}"), format!("b-{round}"));
        let (removed, m1) = tokio::join!(
            give(&core, k.a, k.space, k.b, &[]),
            core.say(k.a, k.conv, &m1_text)
        );
        assert_eq!(removed.status, StatusCode::OK);
        assert_eq!(m1.status, StatusCode::CREATED);
        let m2 = core.say(k.a, k.conv, &format!("m2-{round}")).await;
        assert_eq!(m2.status, StatusCode::CREATED);
        give(&core, k.a, k.space, k.b, &[modo]).await;
        let (sent, removed) = tokio::join!(
            core.say(k.b, k.conv, &b_text),
            give(&core, k.a, k.space, k.b, &[])
        );
        assert_eq!(removed.status, StatusCode::OK);
        assert!(
            sent.status == StatusCode::CREATED || problem(&sent) == missing(),
            "{:?}",
            sent.body
        );
    }
    let got = frames.drain(k.b).await;
    let leaked: Vec<&Value> = got
        .iter()
        .filter(|f| {
            f["data"]["message"]["content"]
                .as_str()
                .is_some_and(|c| c.starts_with("m2-"))
        })
        .collect();
    assert!(leaked.is_empty(), "{leaked:?}");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_send_waiting_on_the_space_lock_rechecks_access_under_it(pool: PgPool) {
    let core = Core::new(pool).await;
    let (k, modo) = setup(&core).await;
    // Retrait non commité, sous `spaces` FOR UPDATE.
    let mut tx = core.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM spaces WHERE id = $1 FOR UPDATE")
        .bind(k.space)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query("DELETE FROM member_roles WHERE role_id = $1 AND user_id = $2")
        .bind(modo)
        .bind(k.b)
        .execute(&mut *tx)
        .await
        .unwrap();
    // B lit encore le salon pour `Access::of` (retrait non visible), puis attend `FOR SHARE`.
    let send = core.say(k.b, k.conv, "tardif");
    let release = async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        tx.commit().await.unwrap();
    };
    let (reply, ()) = tokio::join!(send, release);
    assert_eq!(problem(&reply), missing(), "{:?}", reply.body);
    assert_eq!(core.count("SELECT count(*) FROM messages").await, 0);
}
