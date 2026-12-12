//! Tests d'intégration de `core` : groupes privés (E03-REQ-01 à 06, 12, 27 à 32). Harnais dans `support`.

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

struct Trio {
    a: Uuid,
    b: Uuid,
    c: Uuid,
    t: Uuid,
    space: Uuid,
    conv: Uuid,
}

/// A ami de B et de C ; B et C non amis ; T étranger. Groupe A, B, C créé.
async fn trio(core: &Core) -> Trio {
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    let c = core.user("carol").await;
    let t = core.user("tom").await;
    core.make_friends(a, b, "bob").await;
    core.make_friends(a, c, "carol").await;
    let r = core
        .call(
            "POST",
            "/groups",
            a,
            Some(json!({ "member_ids": [b, c], "name": null })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    Trio {
        a,
        b,
        c,
        t,
        space: r.body["space_id"].as_str().unwrap().parse().unwrap(),
        conv: r.body["conversation_id"].as_str().unwrap().parse().unwrap(),
    }
}

fn raw(
    user: Uuid,
    method: &str,
    path: &str,
    key: Option<&str>,
    body: Option<Value>,
) -> Request<Body> {
    let t = token(7, KID, "messagerie", user, now() + 900);
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::COOKIE, format!("access_token={t}"));
    if let Some(k) = key {
        req = req.header("Idempotency-Key", k);
    }
    let body = match body {
        Some(b) => {
            req = req.header(header::CONTENT_TYPE, "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    req.body(body).unwrap()
}

async fn post_key(core: &Core, user: Uuid, conv: Uuid, content: &str, key: Option<&str>) -> Reply {
    core.send(raw(
        user,
        "POST",
        &format!("/conversations/{conv}/messages"),
        key,
        Some(json!({ "content": content })),
    ))
    .await
}

fn msg_path(conv: Uuid, id: &Value) -> String {
    format!("/conversations/{conv}/messages/{}", id.as_str().unwrap())
}

async fn signal(core: &Core, user: Uuid, conv: Uuid) {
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

async fn create(core: &Core, user: Uuid, body: Value) -> Reply {
    core.call("POST", "/groups", user, Some(body)).await
}

async fn tables(core: &Core) -> [i64; 4] {
    [
        core.count("SELECT count(*) FROM spaces").await,
        core.count("SELECT count(*) FROM groups").await,
        core.count("SELECT count(*) FROM members").await,
        core.count("SELECT count(*) FROM conversations WHERE kind = 'group'")
            .await,
    ]
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn creation_stores_everything_and_notifies_every_member(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    let c = core.user("carol").await;
    core.make_friends(a, b, "bob").await;
    core.make_friends(a, c, "carol").await;
    let mut frames = core.frames(&[a, b, c]).await;
    let r = create(
        &core,
        a,
        json!({ "member_ids": [b, c], "name": "  Projet  " }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.body["kind"], json!("group"));
    assert_eq!(r.body["name"], json!("Projet"));
    assert_eq!(r.body["member_count"], json!(3));
    assert_eq!(r.body["group"]["admin_id"], json!(a));
    assert_eq!(r.body["group"]["add_policy"], json!("admin_only"));
    assert!(r.body["conversation_id"].is_string());
    assert_eq!(tables(&core).await, [1, 1, 3, 1]);
    for u in [a, b, c] {
        let f = frames.next(u).await;
        assert_eq!(f["type"], json!("space.updated"));
        assert_eq!(f["data"]["space"], r.body);
    }
    let r = create(&core, a, json!({ "member_ids": [b] })).await;
    assert_eq!(r.body["name"], Value::Null);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn creation_validation(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let mut friends = vec![];
    for i in 0..10 {
        let name = format!("friend{i}");
        let u = core.user(&name).await;
        core.make_friends(a, u, &name).await;
        friends.push(u);
    }
    let code = |r: &Reply| (r.status, r.body["code"].as_str().map(str::to_owned));
    let r = create(&core, a, json!({ "member_ids": [] })).await;
    assert_eq!(
        code(&r),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("validation_failed".into())
        )
    );
    let r = create(&core, a, json!({ "member_ids": friends })).await;
    assert_eq!(
        code(&r),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("validation_failed".into())
        )
    );
    let r = create(&core, a, json!({ "member_ids": [friends[0], friends[0]] })).await;
    assert_eq!(
        code(&r),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("validation_failed".into())
        )
    );
    let r = create(&core, a, json!({ "member_ids": [friends[0], a] })).await;
    assert_eq!(
        code(&r),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("cannot_target_self".into())
        )
    );
    for name in [
        String::new(),
        "   ".into(),
        "x".repeat(101),
        "a\u{0}b".into(),
    ] {
        let r = create(
            &core,
            a,
            json!({ "member_ids": [friends[0]], "name": name }),
        )
        .await;
        assert_eq!(
            code(&r),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Some("validation_failed".into())
            )
        );
    }
    assert_eq!(tables(&core).await, [0, 0, 0, 0]);
    // Neuf amis et un nom de 100 caractères passent.
    let r = create(
        &core,
        a,
        json!({ "member_ids": &friends[..9], "name": "é".repeat(100) }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.body["member_count"], json!(10));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn non_friend_and_blocked_friend_get_the_same_refusal_and_nothing_is_created(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    let c = core.user("carol").await;
    let d = core.user("dave").await;
    core.make_friends(a, b, "bob").await;
    core.make_friends(a, c, "carol").await;
    core.call("PUT", &format!("/blocks/{a}"), c, None).await;
    let mut frames = core.frames(&[a, b, c]).await;
    let stranger = create(&core, a, json!({ "member_ids": [b, d] })).await;
    let unknown = create(&core, a, json!({ "member_ids": [b, Uuid::now_v7()] })).await;
    let blocked = create(&core, a, json!({ "member_ids": [b, c] })).await;
    for r in [&stranger, &unknown, &blocked] {
        assert_eq!(r.status, StatusCode::FORBIDDEN);
        assert_eq!(r.body["code"], json!("member_add_refused"));
    }
    assert_eq!(stranger.body, blocked.body);
    assert_eq!(stranger.body, unknown.body);
    assert_eq!(tables(&core).await, [0, 0, 0, 0]);
    for u in [a, b, c] {
        frames.none(u).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn friend_blocked_by_the_creator_gets_the_same_refusal(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    let c = core.user("carol").await;
    let d = core.user("dave").await;
    core.make_friends(a, b, "bob").await;
    core.make_friends(a, c, "carol").await;
    core.call("PUT", &format!("/blocks/{c}"), a, None).await;
    let mut frames = core.frames(&[a, b, c]).await;
    let stranger = create(&core, a, json!({ "member_ids": [b, d] })).await;
    let blocked = create(&core, a, json!({ "member_ids": [b, c] })).await;
    assert_eq!(blocked.status, StatusCode::FORBIDDEN);
    assert_eq!(blocked.body["code"], json!("member_add_refused"));
    assert_eq!(blocked.body, stranger.body);
    assert_eq!(tables(&core).await, [0, 0, 0, 0]);
    for u in [a, b, c] {
        frames.none(u).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn spaces_lists_and_reads_are_reserved_to_members(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let r = core.get("/spaces", g.b).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["spaces"].as_array().unwrap().len(), 1);
    assert_eq!(r.body["spaces"][0]["space_id"], json!(g.space));
    let r = core.get("/spaces", g.t).await;
    assert_eq!(r.body, json!({ "spaces": [] }));
    let r = core.get(&format!("/spaces/{}", g.space), g.b).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["member_count"], json!(3));
    for path in [
        format!("/spaces/{}", g.space),
        format!("/spaces/{}", Uuid::now_v7()),
        "/spaces/not-an-id".to_owned(),
    ] {
        let r = core.get(&path, g.t).await;
        assert_eq!(
            (r.status, r.body["code"].as_str()),
            (StatusCode::NOT_FOUND, Some("not_found"))
        );
    }
    // Un MP ne change pas la liste des espaces.
    core.make_friends(g.a, g.t, "tom").await;
    core.call("POST", "/dms", g.a, Some(json!({ "user_id": g.t })))
        .await;
    assert_eq!(
        core.get("/spaces", g.a).await.body["spaces"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn conversation_list_has_group_summaries_and_keeps_dm_summaries(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    core.call("POST", "/dms", g.a, Some(json!({ "user_id": g.b })))
        .await;
    core.say(g.c, g.conv, "salut").await;
    let r = core.get("/conversations", g.b).await;
    let list = r.body["conversations"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    let group = list.iter().find(|c| c["kind"] == json!("group")).unwrap();
    assert_eq!(group["conversation_id"], json!(g.conv));
    assert_eq!(group["space_id"], json!(g.space));
    assert_eq!(group["seq"], json!(1));
    assert_eq!(group["last_message"]["content"], json!("salut"));
    assert!(group.get("peer").is_none());
    assert_eq!(group["read_markers"].as_array().unwrap().len(), 3);
    assert!(
        group["read_markers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["last_read_seq"] == json!(0))
    );
    let dm = list.iter().find(|c| c["kind"] == json!("dm")).unwrap();
    assert_eq!(dm["peer"]["user_id"], json!(g.a));
    assert!(dm.get("space_id").is_none());
    assert_eq!(
        core.get("/conversations", g.t).await.body["conversations"],
        json!([])
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_third_party_gets_404_on_every_conversation_route_before_other_checks(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let sent = core.say(g.b, g.conv, "hello").await;
    let mut frames = core.frames(&[g.a, g.b, g.c, g.t]).await;
    let conv = g.conv;
    let reqs = vec![
        raw(
            g.t,
            "GET",
            &format!("/conversations/{conv}/messages"),
            None,
            None,
        ),
        raw(
            g.t,
            "GET",
            &format!("/conversations/{conv}/messages?limit=abc"),
            None,
            None,
        ),
        raw(
            g.t,
            "GET",
            &format!("/conversations/{conv}/changes"),
            None,
            None,
        ),
        raw(
            g.t,
            "POST",
            &format!("/conversations/{conv}/messages"),
            None,
            Some(json!({ "content": "" })),
        ),
        raw(
            g.t,
            "POST",
            &format!("/conversations/{conv}/messages"),
            Some(&Uuid::now_v7().to_string()),
            Some(json!({ "content": "x" })),
        ),
        raw(
            g.t,
            "PATCH",
            &msg_path(conv, &sent.body["id"]),
            None,
            Some(json!({ "content": "x" })),
        ),
        raw(g.t, "DELETE", &msg_path(conv, &sent.body["id"]), None, None),
        raw(
            g.t,
            "PUT",
            &format!("/conversations/{conv}/read-marker"),
            None,
            Some(json!({ "seq": "bad" })),
        ),
    ];
    for req in reqs {
        let r = core.send(req).await;
        assert_eq!(
            (r.status, r.body["code"].as_str()),
            (StatusCode::NOT_FOUND, Some("not_found"))
        );
    }
    assert_eq!(
        core.count("SELECT seq FROM conversations WHERE kind = 'group'")
            .await,
        1
    );
    frames.none(g.t).await;
    assert_eq!(frames.drain(g.a).await.len(), 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn members_send_without_friendship_and_every_member_gets_the_frame(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let mut frames = core.frames(&[g.a, g.b, g.c, g.t]).await;
    let r = core.say(g.c, g.conv, "salut").await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.body["seq"], json!(1));
    for u in [g.a, g.b, g.c] {
        let f = frames.next(u).await;
        assert_eq!(f["type"], json!("message.created"));
        assert_eq!(f["data"]["conversation_id"], json!(g.conv));
        assert_eq!(f["data"]["seq"], json!(1));
        assert_eq!(f["data"]["message"], r.body);
    }
    frames.none(g.t).await;
    // Lecture par un membre.
    let h = core
        .get(&format!("/conversations/{}/messages", g.conv), g.b)
        .await;
    assert_eq!(h.body["messages"].as_array().unwrap().len(), 1);
    let ch = core
        .get(
            &format!("/conversations/{}/changes?after_seq=0", g.conv),
            g.b,
        )
        .await;
    assert_eq!(ch.body["messages"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn e02_rules_apply_in_a_group(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let code = |r: &Reply| (r.status, r.body["code"].as_str().map(str::to_owned));
    let r = core.say(g.b, g.conv, &"x".repeat(2001)).await;
    assert_eq!(
        code(&r),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("message_too_long".into())
        )
    );
    let r = core.say(g.b, g.conv, "   ").await;
    assert_eq!(
        code(&r),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("message_empty".into())
        )
    );
    let r = post_key(&core, g.b, g.conv, "x", None).await;
    assert_eq!(
        code(&r),
        (
            StatusCode::BAD_REQUEST,
            Some("idempotency_key_required".into())
        )
    );
    assert_eq!(
        core.count("SELECT seq FROM conversations WHERE kind = 'group'")
            .await,
        0
    );

    let m = core.say(g.c, g.conv, "v1").await;
    let path = msg_path(g.conv, &m.body["id"]);
    let r = core
        .call("PATCH", &path, g.b, Some(json!({ "content": "hack" })))
        .await;
    assert_eq!(code(&r), (StatusCode::FORBIDDEN, Some("not_author".into())));
    let mut frames = core.frames(&[g.a, g.b, g.c]).await;
    let r = core
        .call("PATCH", &path, g.c, Some(json!({ "content": "v2" })))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["state"], json!("edited"));
    let r = core.call("DELETE", &path, g.c, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    for u in [g.a, g.b, g.c] {
        let got = frames.drain(u).await;
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|f| f["type"] == json!("message.updated")));
        assert_eq!(got[1]["data"]["message"]["state"], json!("deleted"));
    }
    let r = core
        .call("PATCH", &path, g.c, Some(json!({ "content": "v3" })))
        .await;
    assert_eq!(
        code(&r),
        (StatusCode::CONFLICT, Some("message_deleted".into()))
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn blocks_between_members_do_not_matter(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let m = core.say(g.c, g.conv, "avant").await;
    core.call("PUT", &format!("/blocks/{}", g.c), g.b, None)
        .await;
    let r = core.say(g.c, g.conv, "après").await;
    assert_eq!(r.status, StatusCode::CREATED);
    let r = core
        .call(
            "PATCH",
            &msg_path(g.conv, &m.body["id"]),
            g.c,
            Some(json!({ "content": "édité" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = core
        .get(&format!("/conversations/{}/messages", g.conv), g.b)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["messages"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn replayed_key_gives_one_message_one_seq_one_frame_per_member(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let mut frames = core.frames(&[g.a, g.b, g.c]).await;
    let key = Uuid::now_v7().to_string();
    let r1 = post_key(&core, g.b, g.conv, "une fois", Some(&key)).await;
    let r2 = post_key(&core, g.b, g.conv, "une fois", Some(&key)).await;
    assert_eq!(
        (r1.status, r2.status),
        (StatusCode::CREATED, StatusCode::CREATED)
    );
    assert_eq!(r1.body, r2.body);
    assert_eq!(core.count("SELECT count(*) FROM messages").await, 1);
    assert_eq!(
        core.count("SELECT seq FROM conversations WHERE kind = 'group'")
            .await,
        1
    );
    for u in [g.a, g.b, g.c] {
        assert_eq!(frames.drain(u).await.len(), 1);
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn twenty_concurrent_sends_by_five_members_get_seq_1_to_20(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let mut ids = vec![];
    for i in 0..4 {
        let name = format!("friend{i}");
        let u = core.user(&name).await;
        core.make_friends(a, u, &name).await;
        ids.push(u);
    }
    let r = create(&core, a, json!({ "member_ids": ids })).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let conv: Uuid = r.body["conversation_id"].as_str().unwrap().parse().unwrap();
    let everyone: Vec<Uuid> = std::iter::once(a).chain(ids).collect();
    let sends = (0..20).map(|i| {
        let core = &core;
        let who = everyone[i % 5];
        async move { core.say(who, conv, &format!("m{i}")).await }
    });
    let replies = futures_util::future::join_all(sends).await;
    assert!(replies.iter().all(|r| r.status == StatusCode::CREATED));
    let seqs: Vec<i64> = sqlx::query_scalar("SELECT seq FROM messages ORDER BY seq")
        .fetch_all(&core.pool)
        .await
        .unwrap();
    assert_eq!(seqs, (1..=20).collect::<Vec<i64>>());
    assert_eq!(
        core.count("SELECT seq FROM conversations WHERE kind = 'group'")
            .await,
        20
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn read_marker_reaches_every_member_and_shows_in_the_list(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    for _ in 0..3 {
        core.say(g.a, g.conv, "x").await;
    }
    let mut frames = core.frames(&[g.a, g.b, g.c, g.t]).await;
    let put = |user: Uuid, seq: i64| {
        let path = format!("/conversations/{}/read-marker", g.conv);
        let core = &core;
        async move {
            core.call("PUT", &path, user, Some(json!({ "seq": seq })))
                .await
        }
    };
    assert_eq!(put(g.b, 2).await.status, StatusCode::NO_CONTENT);
    for u in [g.a, g.b, g.c] {
        let f = frames.next(u).await;
        assert_eq!(f["type"], json!("read_marker.updated"));
        assert_eq!(f["data"]["user_id"], json!(g.b));
        assert_eq!(f["data"]["last_read_seq"], json!(2));
    }
    assert_eq!(put(g.t, 2).await.status, StatusCode::NOT_FOUND);
    frames.none(g.t).await;
    let r = core.get("/conversations", g.a).await;
    let markers = r.body["conversations"][0]["read_markers"]
        .as_array()
        .unwrap();
    let of = |u: Uuid| {
        markers.iter().find(|m| m["user_id"] == json!(u)).unwrap()["last_read_seq"].clone()
    };
    assert_eq!((of(g.a), of(g.b), of(g.c)), (json!(0), json!(2), json!(0)));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn typing_reaches_the_other_members_only(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let mut frames = core.frames(&[g.a, g.b, g.c, g.t]).await;
    signal(&core, g.b, g.conv).await;
    for u in [g.a, g.c] {
        let f = frames.next(u).await;
        assert_eq!(f["type"], json!("typing.started"));
        assert_eq!(f["data"]["conversation_id"], json!(g.conv));
        assert_eq!(f["data"]["user_id"], json!(g.b));
    }
    signal(&core, g.t, g.conv).await;
    for u in [g.a, g.b, g.c, g.t] {
        frames.none(u).await;
    }
}
