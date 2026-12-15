//! Tests d'intégration de `core` : fils (E06-REQ-04 à 06, 09, 34 à 42 ; INV-1, INV-2, INV-4, INV-5).
//! Club : A propriétaire, B et C membres, C non ami de A. Trio : groupe A, B, C.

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

fn missing() -> (StatusCode, Option<&'static str>) {
    (StatusCode::NOT_FOUND, Some("not_found"))
}

fn msg(conv: Uuid, m: Uuid) -> String {
    format!("/conversations/{conv}/messages/{m}")
}

async fn seq(core: &Core, conv: Uuid) -> i64 {
    sqlx::query_scalar("SELECT seq FROM conversations WHERE id = $1")
        .bind(conv)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn say(core: &Core, user: Uuid, conv: Uuid, text: &str) -> Uuid {
    let r = core.say(user, conv, text).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    id(&r.body["id"])
}

async fn open(core: &Core, user: Uuid, conv: Uuid, m: Uuid, name: &str) -> Reply {
    core.call(
        "POST",
        &format!("{}/thread", msg(conv, m)),
        user,
        Some(json!({ "name": name })),
    )
    .await
}

async fn thread_of(core: &Core, user: Uuid, conv: Uuid, m: Uuid, name: &str) -> Uuid {
    let r = open(core, user, conv, m, name).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    id(&r.body["conversation_id"])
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

/// « modo » donné à B ; le salon de Club est réservé à « modo ».
async fn private_setup(core: &Core) -> (Club, Uuid) {
    let k = club(core).await;
    let modo = role(core, k.a, k.space, "modo", json!([])).await;
    assert_eq!(
        give(core, k.a, k.space, k.b, &[modo]).await.status,
        StatusCode::OK
    );
    let r = core
        .call(
            "PUT",
            &format!("/servers/{}/channels/{}/access", k.space, k.conv),
            k.a,
            Some(json!({ "private": true, "role_ids": [modo] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    (k, modo)
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn opening_a_thread_advances_the_parent_only_and_tells_every_reader(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = say(&core, k.a, k.conv, "bonjour").await;
    let before = seq(&core, k.conv).await;
    let mut frames = core.frames(&[k.a, k.b, k.c]).await;
    let r = open(&core, k.a, k.conv, m, "  suite  ").await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let t = id(&r.body["conversation_id"]);
    assert_eq!(r.body["name"], json!("suite"));
    assert_eq!(id(&r.body["parent_id"]), k.conv);
    assert_eq!(id(&r.body["root_message_id"]), m);
    assert_eq!(r.body["created_by"], json!(k.a));
    assert_eq!(r.body["seq"], json!(0));
    assert_eq!(seq(&core, k.conv).await, before + 1);
    assert_eq!(seq(&core, t).await, 0);
    for user in [k.a, k.b, k.c] {
        let f = frames.next(user).await;
        assert_eq!(f["type"], json!("message.updated"), "{f}");
        assert_eq!(id(&f["data"]["conversation_id"]), k.conv);
        assert_eq!(f["data"]["seq"], json!(before + 1));
        assert_eq!(
            f["data"]["message"]["thread"],
            json!({ "conversation_id": t, "name": "suite" })
        );
    }
    // Seconde ouverture : le même fil, aucun `seq`, aucune trame.
    let again = open(&core, k.b, k.conv, m, "autre").await;
    assert_eq!(again.status, StatusCode::OK, "{:?}", again.body);
    assert_eq!(id(&again.body["conversation_id"]), t);
    assert_eq!(again.body["name"], json!("suite"));
    assert_eq!(seq(&core, k.conv).await, before + 1);
    frames.none(k.a).await;
    // Le message porte `thread` dans l'historique ; un message sans fil, `null`.
    let n = say(&core, k.a, k.conv, "sans fil").await;
    let h = core
        .get(&format!("/conversations/{}/messages", k.conv), k.b)
        .await;
    let find = |m: Uuid| {
        h.body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| id(&x["id"]) == m)
            .unwrap()
            .clone()
    };
    let h_thread = find(m)["thread"].clone();
    let h_none = find(n)["thread"].clone();
    assert_eq!(h_thread, json!({ "conversation_id": t, "name": "suite" }));
    assert!(h_none.is_null());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn reopening_a_thread_ignores_the_name(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = say(&core, k.a, k.conv, "x").await;
    let other = say(&core, k.a, k.conv, "y").await;
    let first = open(&core, k.a, k.conv, m, "suite").await;
    assert_eq!(first.status, StatusCode::CREATED, "{:?}", first.body);
    let t = id(&first.body["conversation_id"]);
    let too_long = "é".repeat(101);
    for user in [k.a, k.b] {
        for name in ["", too_long.as_str()] {
            let r = open(&core, user, k.conv, m, name).await;
            assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
            assert_eq!(id(&r.body["conversation_id"]), t);
            assert_eq!(r.body["name"], json!("suite"));
        }
    }
    let r = open(&core, k.a, k.conv, other, "").await;
    assert_eq!(
        problem(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_thread_opens_in_a_group_and_in_a_dm_but_never_inside_a_thread(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let m = say(&core, g.b, g.conv, "salut").await;
    let t = thread_of(&core, g.c, g.conv, m, "groupe").await;
    let (dm, a, b) = core.open_dm("dora", "ed").await;
    let dm_msg = say(&core, a, dm, "coucou").await;
    let dt = thread_of(&core, b, dm, dm_msg, "mp").await;
    let kind: String = sqlx::query_scalar("SELECT kind FROM conversations WHERE id = $1")
        .bind(dt)
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(kind, "thread");
    // Racine dans un fil : 422.
    let inner = say(&core, g.a, t, "dans le fil").await;
    let r = open(&core, g.a, t, inner, "fil de fil").await;
    assert_eq!(
        problem(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
    );
    // Message absent : 404.
    let r = open(&core, g.a, g.conv, Uuid::now_v7(), "x").await;
    assert_eq!(problem(&r), missing());
    // Aucun fil dans `GET /conversations`.
    for user in [g.a, a, b] {
        let r = core.get("/conversations", user).await;
        for c in r.body["conversations"].as_array().unwrap() {
            assert_ne!(id(&c["conversation_id"]), t);
            assert_ne!(id(&c["conversation_id"]), dt);
        }
    }
    let r = core.get("/conversations", g.a).await;
    assert_eq!(r.body["conversations"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_bad_name_is_refused_with_422_on_the_name_field(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = say(&core, k.a, k.conv, "x").await;
    let too_long = "é".repeat(101);
    for name in ["", "   ", too_long.as_str(), "a\nb", "a\u{0}b"] {
        let r = open(&core, k.a, k.conv, m, name).await;
        assert_eq!(
            problem(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
            "{name:?}"
        );
        assert!(
            r.body["errors"].to_string().contains("name"),
            "{:?}",
            r.body
        );
    }
    let ok = "é".repeat(100);
    let r = open(&core, k.a, k.conv, m, &ok).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(
        core.count("SELECT count(*) FROM conversations WHERE kind = 'thread'")
            .await,
        1
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_muted_member_a_gone_friend_and_an_erased_root_are_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = say(&core, k.a, k.conv, "x").await;
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/mute", k.space, k.c),
            k.a,
            Some(json!({ "duration_seconds": 3600 })),
        )
        .await;
    assert!(r.status.is_success(), "{:?}", r.body);
    let r = open(&core, k.c, k.conv, m, "muet").await;
    assert_eq!(problem(&r), (StatusCode::FORBIDDEN, Some("member_muted")));
    // MP : après le retrait d'ami, ouverture et envoi dans le fil : `dm_refused`.
    let (dm, a, b) = core.open_dm("dora", "ed").await;
    let dm_msg = say(&core, a, dm, "coucou").await;
    let t = thread_of(&core, a, dm, dm_msg, "mp").await;
    let r = core.call("DELETE", &format!("/friends/{a}"), b, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = open(&core, a, dm, dm_msg, "encore").await;
    assert_eq!(problem(&r), (StatusCode::FORBIDDEN, Some("dm_refused")));
    let r = core.say(a, t, "dans le fil").await;
    assert_eq!(problem(&r), (StatusCode::FORBIDDEN, Some("dm_refused")));
    // Racine supprimée ou retirée : `409`.
    let d = say(&core, k.a, k.conv, "à supprimer").await;
    let r = core.call("DELETE", &msg(k.conv, d), k.a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = open(&core, k.a, k.conv, d, "x").await;
    assert_eq!(problem(&r), (StatusCode::CONFLICT, Some("message_deleted")));
    let w = say(&core, k.b, k.conv, "à retirer").await;
    let r = core
        .call("POST", &format!("{}/removal", msg(k.conv, w)), k.a, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = open(&core, k.a, k.conv, w, "x").await;
    assert_eq!(problem(&r), (StatusCode::CONFLICT, Some("message_removed")));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_thread_has_its_own_seq_and_every_existing_route_works_on_it(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let root = say(&core, k.a, k.conv, "racine").await;
    let t = thread_of(&core, k.a, k.conv, root, "suite").await;
    let parent = seq(&core, k.conv).await;
    let mut frames = core.frames(&[k.a, k.b]).await;
    let m = say(&core, k.b, t, "premier").await;
    assert_eq!(seq(&core, t).await, 1);
    let f = frames.next(k.a).await;
    assert_eq!(f["type"], json!("message.created"));
    assert_eq!(id(&f["data"]["conversation_id"]), t);
    assert_eq!(id(&f["data"]["message"]["conversation_id"]), t);
    frames.drain(k.b).await;
    let r = core
        .call(
            "PATCH",
            &msg(t, m),
            k.b,
            Some(json!({ "content": "modifié" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert!(r.body["thread"].is_null(), "{:?}", r.body);
    let r = core
        .call(
            "PUT",
            &format!("{}/reactions/%F0%9F%91%8D", msg(t, m)),
            k.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let r = core
        .call("PUT", &format!("{}/pin", msg(t, m)), k.a, None)
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let r = core
        .call(
            "PUT",
            &format!("/conversations/{t}/read-marker"),
            k.a,
            Some(json!({ "seq": 2 })),
        )
        .await;
    assert!(r.status.is_success(), "{:?}", r.body);
    assert_eq!(seq(&core, t).await, 4);
    assert_eq!(seq(&core, k.conv).await, parent);
    let pins = core.get(&format!("/conversations/{t}/pins"), k.b).await;
    assert_eq!(pins.body["messages"].as_array().unwrap().len(), 1);
    assert!(pins.body["messages"][0]["thread"].is_null());
    let h = core.get(&format!("/conversations/{t}/messages"), k.b).await;
    assert_eq!(h.status, StatusCode::OK);
    assert_eq!(h.body["messages"].as_array().unwrap().len(), 1);
    let ch = core
        .get(&format!("/conversations/{t}/changes?after_seq=0"), k.b)
        .await;
    assert_eq!(ch.status, StatusCode::OK, "{:?}", ch.body);
    assert_eq!(ch.body["messages"].as_array().unwrap().len(), 1);
    assert!(ch.body["messages"][0]["thread"].is_null());
    // Édition, réaction et épingle : trames `message.updated` portant l'identifiant du fil.
    let updates: Vec<Value> = frames
        .drain(k.a)
        .await
        .into_iter()
        .filter(|f| f["type"] == json!("message.updated"))
        .collect();
    assert_eq!(updates.len(), 3, "{updates:?}");
    for f in &updates {
        assert_eq!(id(&f["data"]["conversation_id"]), t, "{f}");
    }
    // Saisie : les destinataires du parent, avec l'identifiant du fil.
    core.nats
        .publish(
            "gateway.typing.started",
            json!({ "user_id": k.b, "conversation_id": t })
                .to_string()
                .into(),
        )
        .await
        .unwrap();
    let f = frames.next(k.a).await;
    assert_eq!(f["type"], json!("typing.started"), "{f}");
    assert_eq!(id(&f["data"]["conversation_id"]), t);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_gate_is_called_once_for_a_channel_thread(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let root = say(&core, k.a, k.conv, "racine").await;
    let t = thread_of(&core, k.a, k.conv, root, "suite").await;
    let base = core.moderation.calls();
    say(&core, k.b, t, "dans le fil").await;
    assert_eq!(core.moderation.calls(), base + 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_gate_is_never_called_for_a_group_thread(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let m = say(&core, g.a, g.conv, "x").await;
    let gt = thread_of(&core, g.a, g.conv, m, "g").await;
    let base = core.moderation.calls();
    say(&core, g.b, gt, "dans le fil").await;
    assert_eq!(core.moderation.calls(), base);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn threads_are_listed_newest_first_by_page(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let mut made = vec![];
    for i in 0..3 {
        let m = say(&core, k.a, k.conv, &format!("m{i}")).await;
        made.push(thread_of(&core, k.a, k.conv, m, &format!("fil {i}")).await);
    }
    let list = |q: String| {
        let core = &core;
        async move {
            core.get(&format!("/conversations/{}/threads{q}", k.conv), k.b)
                .await
        }
    };
    let r = list(String::new()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let ids: Vec<Uuid> = r.body["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| id(&t["conversation_id"]))
        .collect();
    assert_eq!(ids, vec![made[2], made[1], made[0]]);
    let r = list("?limit=1".into()).await;
    assert_eq!(r.body["threads"].as_array().unwrap().len(), 1);
    assert_eq!(id(&r.body["threads"][0]["conversation_id"]), made[2]);
    let r = list(format!("?limit=1&before={}", made[2])).await;
    assert_eq!(id(&r.body["threads"][0]["conversation_id"]), made[1]);
    for q in ["?limit=0", "?limit=101", "?limit=x", "?before=zzz"] {
        let r = list(q.into()).await;
        assert_eq!(
            problem(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
            "{q}"
        );
    }
    // Sur un fil, la liste est vide.
    let r = core
        .get(&format!("/conversations/{}/threads", made[0]), k.b)
        .await;
    assert_eq!(r.body["threads"], json!([]));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn erasing_the_root_empties_the_name_and_the_thread_stays_writable(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let first = say(&core, k.a, k.conv, "une").await;
    let second = say(&core, k.b, k.conv, "deux").await;
    let t1 = thread_of(&core, k.a, k.conv, first, "un").await;
    let t2 = thread_of(&core, k.a, k.conv, second, "deux").await;
    let r = core.call("DELETE", &msg(k.conv, first), k.a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = core
        .call(
            "POST",
            &format!("{}/removal", msg(k.conv, second)),
            k.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let h = core
        .get(&format!("/conversations/{}/messages", k.conv), k.b)
        .await;
    for m in h.body["messages"].as_array().unwrap() {
        assert!(m["thread"]["name"].is_null(), "{m}");
        assert!(m["thread"]["conversation_id"].is_string(), "{m}");
    }
    let l = core
        .get(&format!("/conversations/{}/threads", k.conv), k.b)
        .await;
    assert_eq!(l.body["threads"].as_array().unwrap().len(), 2);
    for t in l.body["threads"].as_array().unwrap() {
        assert!(t["name"].is_null(), "{t}");
    }
    for t in [t1, t2] {
        let r = core.say(k.b, t, "toujours là").await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    }
    assert_eq!(
        core.count("SELECT count(*) FROM messages WHERE state IN ('deleted', 'removed')")
            .await,
        2
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleting_the_parent_channel_deletes_its_threads_and_their_messages(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let r = core
        .call(
            "POST",
            &format!("/servers/{}/channels", k.space),
            k.a,
            Some(json!({ "name": "autre", "category_id": null })),
        )
        .await;
    assert!(r.status.is_success(), "{:?}", r.body);
    let ch = id(&r.body["conversation_id"]);
    let m = say(&core, k.a, ch, "racine").await;
    let t = thread_of(&core, k.a, ch, m, "suite").await;
    say(&core, k.b, t, "dans le fil").await;
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{}/channels/{ch}", k.space),
            k.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.body);
    assert_eq!(
        core.count("SELECT count(*) FROM conversations WHERE kind = 'thread'")
            .await,
        0
    );
    let r = core.get(&format!("/conversations/{t}/messages"), k.a).await;
    assert_eq!(problem(&r), missing());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn without_the_role_every_route_of_a_private_channel_thread_answers_not_found(pool: PgPool) {
    let core = Core::new(pool).await;
    let (k, _) = private_setup(&core).await;
    let root = say(&core, k.a, k.conv, "secret").await;
    let t = thread_of(&core, k.a, k.conv, root, "suite").await;
    let inner = say(&core, k.a, t, "dans le fil").await;
    let mut frames = core.frames(&[k.a, k.b, k.c]).await;
    let c = k.c;
    let replies = [
        core.get(&format!("/conversations/{t}/messages"), c).await,
        core.get(&format!("/conversations/{t}/changes?after_seq=0"), c)
            .await,
        core.get(&format!("/conversations/{t}/pins"), c).await,
        core.get(&format!("/conversations/{t}/threads"), c).await,
        core.say(c, t, "intrus").await,
        core.call("PATCH", &msg(t, inner), c, Some(json!({ "content": "x" })))
            .await,
        core.call("DELETE", &msg(t, inner), c, None).await,
        core.call("POST", &format!("{}/removal", msg(t, inner)), c, None)
            .await,
        core.call("PUT", &format!("{}/pin", msg(t, inner)), c, None)
            .await,
        core.call(
            "PUT",
            &format!("{}/reactions/%F0%9F%91%8D", msg(t, inner)),
            c,
            None,
        )
        .await,
        core.call("POST", &format!("{}/reports", msg(t, inner)), c, None)
            .await,
        core.call(
            "PUT",
            &format!("/conversations/{t}/read-marker"),
            c,
            Some(json!({ "seq": 1 })),
        )
        .await,
        open(&core, c, k.conv, root, "x").await,
        open(&core, c, t, inner, "x").await,
        core.get(&format!("/conversations/{}/threads", k.conv), c)
            .await,
    ];
    for r in &replies {
        assert_eq!(problem(r), missing(), "{:?}", r.body);
    }
    for user in [k.a, k.c] {
        core.nats
            .publish(
                "gateway.typing.started",
                json!({ "user_id": user, "conversation_id": t })
                    .to_string()
                    .into(),
            )
            .await
            .unwrap();
    }
    say(&core, k.a, t, "encore").await;
    frames.drain(k.a).await;
    frames.none(c).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn losing_the_role_loses_the_thread(pool: PgPool) {
    let core = Core::new(pool).await;
    let (k, _) = private_setup(&core).await;
    let root = say(&core, k.a, k.conv, "secret").await;
    let t = thread_of(&core, k.a, k.conv, root, "suite").await;
    let r = core.get(&format!("/conversations/{t}/messages"), k.b).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        give(&core, k.a, k.space, k.b, &[]).await.status,
        StatusCode::OK
    );
    let mut frames = core.frames(&[k.a, k.b]).await;
    say(&core, k.a, t, "après").await;
    let r = core.get(&format!("/conversations/{t}/messages"), k.b).await;
    assert_eq!(problem(&r), missing());
    let r = core.say(k.b, t, "x").await;
    assert_eq!(problem(&r), missing());
    frames.drain(k.a).await;
    frames.none(k.b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_report_in_a_private_thread_reaches_readers_of_the_channel_only(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let reader = role(&core, k.a, k.space, "lecteur", json!([])).await;
    let modo = role(&core, k.a, k.space, "modo", json!(["manage_messages"])).await;
    assert_eq!(
        give(&core, k.a, k.space, k.c, &[reader]).await.status,
        StatusCode::OK
    );
    assert_eq!(
        give(&core, k.a, k.space, k.b, &[modo]).await.status,
        StatusCode::OK
    );
    let r = core
        .call(
            "PUT",
            &format!("/servers/{}/channels/{}/access", k.space, k.conv),
            k.a,
            Some(json!({ "private": true, "role_ids": [reader] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let root = say(&core, k.a, k.conv, "racine").await;
    let t = thread_of(&core, k.a, k.conv, root, "suite").await;
    let inner = say(&core, k.a, t, "texte").await;
    let r = core
        .call("POST", &format!("{}/reports", msg(t, inner)), k.c, None)
        .await;
    assert!(r.status.is_success(), "{:?}", r.body);
    let list = core.get(&format!("/spaces/{}/alerts", k.space), k.a).await;
    assert_eq!(list.status, StatusCode::OK, "{:?}", list.body);
    let alerts = list.body["alerts"].as_array().unwrap();
    assert_eq!(alerts.len(), 1);
    assert_eq!(id(&alerts[0]["conversation_id"]), t);
    let alert = id(&alerts[0]["alert_id"]);
    let r = core
        .get(&format!("/spaces/{}/alerts/{alert}", k.space), k.a)
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let list = core.get(&format!("/spaces/{}/alerts", k.space), k.b).await;
    assert_eq!(list.status, StatusCode::OK, "{:?}", list.body);
    assert_eq!(list.body["alerts"], json!([]));
    let r = core
        .get(&format!("/spaces/{}/alerts/{alert}", k.space), k.b)
        .await;
    assert_eq!(problem(&r), missing());
}
