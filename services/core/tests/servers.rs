//! Tests d'intégration de `core` : serveurs et salons (E04-REQ-01 à E04-REQ-20).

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

fn msgs(conv: Uuid) -> String {
    format!("/conversations/{conv}/messages")
}

fn types(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .map(|f| f["type"].as_str().unwrap().to_owned())
        .collect()
}

/// `n` serveurs de plus pour `user`, par SQL.
async fn fill_servers(core: &Core, user: Uuid, n: i32) {
    sqlx::query(
        "WITH s AS (INSERT INTO spaces (id, kind, name) \
                    SELECT gen_random_uuid(), 'server', 'x' FROM generate_series(1, $2) RETURNING id), \
              sv AS (INSERT INTO servers (space_id, owner_id) SELECT id, $1 FROM s) \
         INSERT INTO members (space_id, user_id) SELECT id, $1 FROM s",
    )
    .bind(user)
    .bind(n)
    .execute(&core.pool)
    .await
    .unwrap();
}

async fn create(core: &Core, user: Uuid, body: Value) -> Reply {
    core.call("POST", "/servers", user, Some(body)).await
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn creation_makes_owner_and_general_channel(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let mut frames = core.frames(&[a]).await;
    let r = create(&core, a, json!({ "name": "  Club " })).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(r.body["kind"], json!("server"));
    assert_eq!(r.body["name"], json!("Club"));
    assert_eq!(r.body["server"]["owner_id"], json!(a));
    assert_eq!(r.body["conversation_id"], Value::Null);
    assert!(r.body.get("group").is_none());
    let space = uid(&r.body["space_id"]);
    let f = frames.next(a).await;
    assert_eq!(f["type"], json!("space.updated"));
    assert_eq!(f["data"]["space"]["space_id"], json!(space));
    let r = core.get(&format!("/servers/{space}/channels"), a).await;
    assert_eq!(r.status, StatusCode::OK);
    let ch = &r.body["layout"]["channels"][0];
    assert_eq!(ch["name"], json!("général"));
    assert_eq!(ch["category_id"], Value::Null);
    assert_eq!(ch["position"], json!(0));
    assert_eq!(r.body["layout"]["categories"], json!([]));
    assert_eq!(r.body["channels"][0]["seq"], json!(0));
    assert_eq!(r.body["channels"][0]["last_read_seq"], json!(0));
    let members = core.get(&format!("/spaces/{space}/members"), a).await;
    assert_eq!(members.body["members"][0]["is_owner"], json!(true));
    assert_eq!(members.body["members"][0]["is_admin"], json!(false));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn invalid_names_are_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    for body in [
        json!({ "name": "" }),
        json!({ "name": "   " }),
        json!({ "name": "x".repeat(101) }),
        json!({ "name": "a\u{7}b" }),
        json!({ "name": "a\nb" }),
        json!({}),
    ] {
        let r = create(&core, a, body.clone()).await;
        assert_eq!(
            (r.status, r.body["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
            "{body}"
        );
    }
    assert_eq!(core.count("SELECT count(*) FROM servers").await, 0);
    let r = create(&core, a, json!({ "name": "x".repeat(100) })).await;
    assert_eq!(r.status, StatusCode::CREATED);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn creation_and_add_stop_at_the_server_limit(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let d = core.user("dave").await;
    core.make_friends(a, d, "dave").await;
    fill_servers(&core, a, 99).await;
    let r = create(&core, a, json!({ "name": "cent" })).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let space = uid(&r.body["space_id"]);
    let r = create(&core, a, json!({ "name": "cent un" })).await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("server_limit_reached"))
    );
    fill_servers(&core, d, 100).await;
    let r = core
        .call(
            "POST",
            &format!("/spaces/{space}/members"),
            a,
            Some(json!({ "user_id": d })),
        )
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("server_limit_reached"))
    );
    assert_eq!(
        core.count("SELECT count(*) FROM members WHERE space_id IN (SELECT id FROM spaces WHERE name = 'cent')")
            .await,
        1
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn spaces_list_carries_the_server_and_the_channels_stay_out_of_conversations(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = core.get("/spaces", t.b).await;
    let spaces = r.body["spaces"].as_array().unwrap();
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0]["space_id"], json!(t.space));
    assert_eq!(spaces[0]["conversation_id"], Value::Null);
    assert_eq!(spaces[0]["server"]["owner_id"], json!(t.a));
    assert_eq!(spaces[0]["member_count"], json!(3));
    assert_eq!(
        core.say(t.b, t.conv, "salut").await.status,
        StatusCode::CREATED
    );
    let r = core.get("/conversations", t.b).await;
    assert_eq!(r.body["conversations"], json!([]));
    let r = core.get(&format!("/spaces/{}", t.space), t.c).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn channels_report_seq_and_own_read_position(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    for _ in 0..3 {
        core.say(t.a, t.conv, "x").await;
    }
    let r = core
        .call(
            "PUT",
            &format!("/conversations/{}/read-marker", t.conv),
            t.b,
            Some(json!({ "seq": 2 })),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = core
        .get(&format!("/servers/{}/channels", t.space), t.b)
        .await;
    assert_eq!(r.body["channels"][0]["seq"], json!(3));
    assert_eq!(r.body["channels"][0]["last_read_seq"], json!(2));
    let r = core
        .get(&format!("/servers/{}/channels", t.space), t.c)
        .await;
    assert_eq!(r.body["channels"][0]["last_read_seq"], json!(0));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_member_adds_a_friend_and_frames_go_out(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    core.make_friends(a, b, "bob").await;
    let r = create(&core, a, json!({ "name": "Club" })).await;
    let space = uid(&r.body["space_id"]);
    let mut frames = core.frames(&[a, b]).await;
    let r = core
        .call(
            "POST",
            &format!("/spaces/{space}/members"),
            a,
            Some(json!({ "user_id": b })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(r.body["user_id"], json!(b));
    assert_eq!(r.body["is_owner"], json!(false));
    assert_eq!(types(&frames.drain(a).await), ["member.updated"]);
    assert_eq!(
        types(&frames.drain(b).await),
        ["member.updated", "space.updated"]
    );
    let r = core
        .call(
            "POST",
            &format!("/spaces/{space}/members"),
            a,
            Some(json!({ "user_id": b })),
        )
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("already_member"))
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn only_friends_can_be_added_and_a_block_looks_the_same(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let path = format!("/spaces/{}/members", t.space);
    let stranger = core
        .call("POST", &path, t.b, Some(json!({ "user_id": t.t })))
        .await;
    assert_eq!(
        (stranger.status, stranger.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("member_add_refused"))
    );
    // Un ami devenu bloqué : même refus, même corps.
    let d = core.user("dave").await;
    core.make_friends(t.b, d, "dave").await;
    core.call("PUT", &format!("/blocks/{d}"), t.b, None).await;
    let blocked = core
        .call("POST", &path, t.b, Some(json!({ "user_id": d })))
        .await;
    assert_eq!(blocked.status, StatusCode::FORBIDDEN);
    assert_eq!(blocked.body, stranger.body);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_full_server_refuses_the_add(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    core.make_friends(a, b, "bob").await;
    let r = create(&core, a, json!({ "name": "Club" })).await;
    let space = uid(&r.body["space_id"]);
    sqlx::query("INSERT INTO members (space_id, user_id) SELECT $1, gen_random_uuid() FROM generate_series(1, 999)")
        .bind(space)
        .execute(&core.pool)
        .await
        .unwrap();
    let r = core
        .call(
            "POST",
            &format!("/spaces/{space}/members"),
            a,
            Some(json!({ "user_id": b })),
        )
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("space_full"))
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_new_member_reads_the_whole_history(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    for text in ["un", "deux"] {
        core.say(t.a, t.conv, text).await;
    }
    let d = core.user("dave").await;
    core.make_friends(t.b, d, "dave").await;
    let r = core
        .call(
            "POST",
            &format!("/spaces/{}/members", t.space),
            t.b,
            Some(json!({ "user_id": d })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    let r = core.get(&msgs(t.conv), d).await;
    assert_eq!(r.body["messages"].as_array().unwrap().len(), 2);
    let r = core
        .get(&format!("/conversations/{}/changes?after_seq=0", t.conv), d)
        .await;
    assert_eq!(r.body["messages"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn members_talk_without_friendship_and_inv3_holds(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    // C n'est pas ami de A ; un blocage n'a aucun effet.
    core.call("PUT", &format!("/blocks/{}", t.c), t.a, None)
        .await;
    let mut frames = core.frames(&[t.a, t.b, t.c, t.t]).await;
    let r = core.say(t.c, t.conv, "bonjour").await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let id = uid(&r.body["id"]);
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM messages WHERE id = $1")
        .bind(id)
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(stored, 1);
    for user in [t.a, t.b, t.c] {
        let f = frames.next(user).await;
        assert_eq!(f["type"], json!("message.created"));
        assert_eq!(f["data"]["message"]["content"], json!("bonjour"));
    }
    frames.none(t.t).await;
    let r = core.get(&msgs(t.conv), t.a).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn latency_samples_are_kept_for_a_channel_message(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let m = core.say(t.a, t.conv, "x").await.body["id"].clone();
    let batch = |id: &Value| json!({ "samples": [{ "message_id": id, "latency_ms": 12 }] });
    // L'auteur ne mesure pas son propre message.
    core.call("POST", "/latency-samples", t.a, Some(batch(&m)))
        .await;
    assert_eq!(core.count("SELECT count(*) FROM latency_samples").await, 0);
    let r = core
        .call("POST", "/latency-samples", t.b, Some(batch(&m)))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let rows: Vec<(Uuid, i32)> =
        sqlx::query_as("SELECT recipient_id, latency_ms FROM latency_samples")
            .fetch_all(&core.pool)
            .await
            .unwrap();
    assert_eq!(rows, vec![(t.b, 12)]);
    // Un tiers hors du serveur n'en garde pas.
    core.call("POST", "/latency-samples", t.t, Some(batch(&m)))
        .await;
    assert_eq!(core.count("SELECT count(*) FROM latency_samples").await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn e02_rules_apply_to_channel_messages(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = core.say(t.a, t.conv, "   ").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("message_empty"))
    );
    let r = core.say(t.a, t.conv, "salut").await;
    let id = uid(&r.body["id"]);
    let path = format!("{}/{id}", msgs(t.conv));
    let r = core
        .call("PATCH", &path, t.b, Some(json!({ "content": "pirate" })))
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("not_author"))
    );
    // Même clé d'idempotence : même message.
    let key = Uuid::now_v7().to_string();
    let send = || {
        let tok = token(7, KID, "messagerie", t.b, now() + 900);
        axum::http::Request::builder()
            .method("POST")
            .uri(msgs(t.conv))
            .header(axum::http::header::COOKIE, format!("access_token={tok}"))
            .header(axum::http::header::CONTENT_TYPE, "application/json")
            .header("idempotency-key", key.clone())
            .body(axum::body::Body::from(
                json!({ "content": "once" }).to_string(),
            ))
            .unwrap()
    };
    let first = core.send(send()).await;
    let second = core.send(send()).await;
    assert_eq!(first.status, StatusCode::CREATED);
    assert_eq!(first.body, second.body);
    assert_eq!(core.count("SELECT count(*) FROM messages").await, 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_sends_get_consecutive_seq(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let d = core.user("dave").await;
    let e = core.user("erin").await;
    core.make_friends(t.b, d, "dave").await;
    core.make_friends(t.b, e, "erin").await;
    for who in [d, e] {
        let r = core
            .call(
                "POST",
                &format!("/spaces/{}/members", t.space),
                t.b,
                Some(json!({ "user_id": who })),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED);
    }
    let users = [t.a, t.b, t.c, d, e];
    let sends = (0..20).map(|i| core.say(users[i % 5], t.conv, "x"));
    let replies = futures_util::future::join_all(sends).await;
    assert!(replies.iter().all(|r| r.status == StatusCode::CREATED));
    let mut seqs: Vec<i64> = replies
        .iter()
        .map(|r| r.body["seq"].as_i64().unwrap())
        .collect();
    seqs.sort();
    assert_eq!(seqs, (1..=20).collect::<Vec<i64>>());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn non_members_get_not_found_everywhere(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let m = core.say(t.a, t.conv, "x").await.body["id"].clone();
    let id = uid(&m);
    let tom = t.t;
    for (method, path, body) in [
        ("GET", msgs(t.conv), None),
        ("POST", msgs(t.conv), Some(json!({ "content": "x" }))),
        (
            "GET",
            format!("/conversations/{}/changes?after_seq=0", t.conv),
            None,
        ),
        (
            "PATCH",
            format!("{}/{id}", msgs(t.conv)),
            Some(json!({ "content": "x" })),
        ),
        ("DELETE", format!("{}/{id}", msgs(t.conv)), None),
        ("POST", format!("{}/{id}/removal", msgs(t.conv)), None),
        (
            "PUT",
            format!("/conversations/{}/read-marker", t.conv),
            Some(json!({ "seq": 1 })),
        ),
        ("GET", format!("/servers/{}/channels", t.space), None),
        ("GET", format!("/spaces/{}", t.space), None),
        (
            "POST",
            format!("/spaces/{}/members", t.space),
            Some(json!({ "user_id": tom })),
        ),
    ] {
        let r = core.call(method, &path, tom, body).await;
        assert_eq!(
            (r.status, r.body["code"].as_str()),
            (StatusCode::NOT_FOUND, Some("not_found")),
            "{method} {path}"
        );
    }
    let r = core
        .get(&format!("/servers/{}/channels", Uuid::now_v7()), tom)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_vanished_channel_gives_not_found(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    assert_eq!(core.say(t.a, t.conv, "x").await.status, StatusCode::CREATED);
    sqlx::query("DELETE FROM conversations WHERE id = $1")
        .bind(t.conv)
        .execute(&core.pool)
        .await
        .unwrap();
    let r = core.say(t.a, t.conv, "y").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn removal_in_a_channel_needs_manage_messages(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let id = uid(&core.say(t.b, t.conv, "x").await.body["id"]);
    let path = format!("{}/{id}/removal", msgs(t.conv));
    let r = core.call("POST", &path, t.b, None).await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("permission_denied"))
    );
    let r = core.call("POST", &path, t.a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let state: String = sqlx::query_scalar("SELECT state FROM messages WHERE id = $1")
        .bind(id)
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(state, "removed");
}

async fn typing(core: &Core, user: Uuid, conv: Uuid) {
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

#[sqlx::test(migrator = "MIGRATOR")]
async fn typing_reaches_the_other_members(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c, t.t]).await;
    typing(&core, t.b, t.conv).await;
    for user in [t.a, t.c] {
        let f = frames.next(user).await;
        assert_eq!(f["type"], json!("typing.started"));
        assert_eq!(f["data"]["user_id"], json!(t.b));
    }
    frames.none(t.b).await;
    frames.none(t.t).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn read_marker_stays_private_in_a_channel(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    core.say(t.a, t.conv, "x").await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = core
        .call(
            "PUT",
            &format!("/conversations/{}/read-marker", t.conv),
            t.b,
            Some(json!({ "seq": 1 })),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let f = frames.next(t.b).await;
    assert_eq!(f["type"], json!("read_marker.updated"));
    assert_eq!(f["data"]["last_read_seq"], json!(1));
    frames.none(t.a).await;
    frames.none(t.c).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_gate_runs_on_create_and_edit_only(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let mut frames = core.frames(&[t.a, t.b]).await;
    assert_eq!(core.moderation.calls(), 0);
    let r = core.say(t.a, t.conv, "un").await;
    let id = uid(&r.body["id"]);
    assert_eq!(core.moderation.calls(), 1);
    assert_eq!(frames.next(t.b).await["type"], json!("message.created"));
    let path = format!("{}/{id}", msgs(t.conv));
    let r = core
        .call("PATCH", &path, t.a, Some(json!({ "content": "deux" })))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(core.moderation.calls(), 2);
    assert_eq!(r.body["state"], json!("edited"));
    assert_eq!(r.body["content"], json!("deux"));
    assert_eq!(frames.next(t.b).await["type"], json!("message.updated"));
    let r = core.call("DELETE", &path, t.a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.moderation.calls(), 2);
    let f = frames.next(t.b).await;
    assert_eq!(f["type"], json!("message.updated"));
    assert_eq!(f["data"]["message"]["state"], json!("deleted"));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn dm_and_group_messages_skip_the_gate(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, a, _b) = core.open_dm("dina", "eli").await;
    let id = uid(&core.say(a, conv, "mp").await.body["id"]);
    core.call(
        "PATCH",
        &format!("{}/{id}", msgs(conv)),
        a,
        Some(json!({ "content": "mp2" })),
    )
    .await;
    let g = trio(&core).await;
    let id = uid(&core.say(g.a, g.conv, "groupe").await.body["id"]);
    let r = core
        .call(
            "PATCH",
            &format!("{}/{id}", msgs(g.conv)),
            g.a,
            Some(json!({ "content": "groupe2" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(core.moderation.calls(), 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn group_routes_refuse_a_server(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let r = create(&core, g.a, json!({ "name": "Club" })).await;
    let space = uid(&r.body["space_id"]);
    let r = core
        .call(
            "PATCH",
            &format!("/groups/{space}"),
            g.a,
            Some(json!({ "add_policy": "all_members" })),
        )
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );
    let r = core
        .call(
            "PUT",
            &format!("/groups/{space}/admin"),
            g.a,
            Some(json!({ "user_id": g.b })),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // Une organisation de serveur demandée pour un groupe : 404 aussi.
    let r = core
        .get(&format!("/servers/{}/channels", g.space), g.a)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_owner_cannot_leave_a_server(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let path = format!("/spaces/{}/members/me", t.space);
    let r = core.call("DELETE", &path, t.a, None).await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("owner_cannot_leave"))
    );
    let still: i64 =
        sqlx::query_scalar("SELECT count(*) FROM members WHERE space_id = $1 AND user_id = $2")
            .bind(t.space)
            .bind(t.a)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!(still, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn exclusion_is_open_on_a_server(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let path = format!("/spaces/{}/members/{}", t.space, t.b);
    let r = core.call("DELETE", &path, t.a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
}
