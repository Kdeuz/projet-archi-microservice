//! Tests d'intégration de `core` : liens d'invitation (E04-REQ-03, 08, 09, 21 à 30).

mod support;

use std::time::Duration;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

fn types(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .map(|f| f["type"].as_str().unwrap().to_owned())
        .collect()
}

fn code_of(r: &Reply) -> String {
    r.body["code"].as_str().unwrap().to_owned()
}

fn problem(r: &Reply) -> (StatusCode, Option<&str>) {
    (r.status, r.body["code"].as_str())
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

async fn fill_members(core: &Core, space: Uuid, n: i32) {
    sqlx::query(
        "INSERT INTO members (space_id, user_id) SELECT $1, gen_random_uuid() FROM generate_series(1, $2)",
    )
    .bind(space)
    .bind(n)
    .execute(&core.pool)
    .await
    .unwrap();
}

async fn invite(core: &Core, space: Uuid, user: Uuid, body: Option<Value>) -> Reply {
    core.call("POST", &format!("/servers/{space}/invites"), user, body)
        .await
}

async fn accept(core: &Core, code: &str, user: Uuid) -> Reply {
    core.call("POST", &format!("/invites/{code}/accept"), user, None)
        .await
}

async fn expire(core: &Core, code: &str) {
    sqlx::query("UPDATE invites SET expires_at = now() - interval '1 minute' WHERE code = $1")
        .bind(code)
        .execute(&core.pool)
        .await
        .unwrap();
}

async fn uses(core: &Core, code: &str) -> i32 {
    sqlx::query_scalar("SELECT uses FROM invites WHERE code = $1")
        .bind(code)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn creation_defaults_to_one_day_and_no_limit(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = invite(&core, t.space, t.b, None).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let code = code_of(&r);
    assert_eq!(code.len(), 12);
    assert!(code.bytes().all(|b| b.is_ascii_alphanumeric()));
    assert_eq!(r.body["space_id"], json!(t.space));
    assert_eq!(r.body["creator_id"], json!(t.b));
    assert_eq!(r.body["max_uses"], Value::Null);
    assert_eq!(r.body["uses"], json!(0));
    let secs: f64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM expires_at - created_at)::float8 FROM invites WHERE code = $1",
    )
    .bind(&code)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!(secs, 86400.0);
    // Valeurs choisies, `null` : sans limite.
    let r = invite(
        &core,
        t.space,
        t.b,
        Some(json!({ "max_age_seconds": null, "max_uses": 5 })),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.body["expires_at"], Value::Null);
    assert_eq!(r.body["max_uses"], json!(5));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn values_outside_the_lists_are_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = invite(
        &core,
        t.space,
        t.b,
        Some(json!({ "max_age_seconds": 120, "max_uses": 3 })),
    )
    .await;
    assert_eq!(
        problem(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
    );
    for body in [
        json!({ "max_age_seconds": 120 }),
        json!({ "max_uses": 3 }),
        json!({ "max_uses": "5" }),
        json!({ "max_uses": 5.5 }),
        json!([1]),
    ] {
        let r = invite(&core, t.space, t.b, Some(body)).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.body);
    }
    assert_eq!(core.count("SELECT count(*) FROM invites").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_owner_lists_every_active_invite_a_member_their_own(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let by_a = code_of(&invite(&core, t.space, t.a, None).await);
    let by_b = code_of(&invite(&core, t.space, t.b, None).await);
    let by_b_dead = code_of(&invite(&core, t.space, t.b, None).await);
    expire(&core, &by_b_dead).await;
    let path = format!("/servers/{}/invites", t.space);
    let r = core.get(&path, t.a).await;
    assert_eq!(r.status, StatusCode::OK);
    let codes: Vec<&str> = r.body["invites"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes.len(), 2);
    assert!(codes.contains(&by_a.as_str()) && codes.contains(&by_b.as_str()));
    let r = core.get(&path, t.b).await;
    assert_eq!(r.body["invites"].as_array().unwrap().len(), 1);
    assert_eq!(r.body["invites"][0]["code"], json!(by_b));
    let r = core.get(&path, t.c).await;
    assert_eq!(r.body["invites"], json!([]));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_non_member_gets_not_found_on_the_server_invite_routes(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let code = code_of(&invite(&core, t.space, t.b, None).await);
    let path = format!("/servers/{}/invites", t.space);
    for (method, p, body) in [
        ("GET", path.clone(), None),
        ("POST", path.clone(), Some(json!({ "max_uses": 3 }))),
        ("POST", path.clone(), Some(json!({ "max_uses": 7 }))),
        ("DELETE", format!("{path}/{code}"), None),
    ] {
        let r = core.call(method, &p, t.t, body).await;
        assert_eq!(
            problem(&r),
            (StatusCode::NOT_FOUND, Some("not_found")),
            "{method} {p}"
        );
    }
    // Un groupe n'est pas un serveur.
    let f = core.user("frank").await;
    core.make_friends(t.a, f, "frank").await;
    let g = core
        .call(
            "POST",
            "/groups",
            t.a,
            Some(json!({ "member_ids": [f], "name": null })),
        )
        .await;
    let group: Uuid = g.body["space_id"].as_str().unwrap().parse().unwrap();
    let r = core
        .call("POST", &format!("/servers/{group}/invites"), t.a, None)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_preview_shows_the_server_and_nothing_inside(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let code = code_of(&invite(&core, t.space, t.b, None).await);
    let d = core.user("dave").await;
    let r = core.get(&format!("/invites/{code}"), d).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["code"], json!(code));
    assert_eq!(r.body["is_member"], json!(false));
    assert_eq!(r.body["space"]["name"], json!("Club"));
    assert_eq!(r.body["space"]["member_count"], json!(3));
    assert_eq!(r.body["space"]["icon_file_id"], Value::Null);
    assert_eq!(r.body["space"]["space_id"], json!(t.space));
    let text = r.body.to_string();
    assert!(
        !text.contains("conversation_id") && !text.contains("message"),
        "{text}"
    );
    let r = core.get(&format!("/invites/{code}"), t.c).await;
    assert_eq!(r.body["is_member"], json!(true));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn an_inactive_link_is_gone_and_an_unknown_one_not_found(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let d = core.user("dave").await;
    let code = code_of(&invite(&core, t.space, t.b, None).await);
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{}/invites/{code}", t.space),
            t.b,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = core.get(&format!("/invites/{code}"), d).await;
    assert_eq!(problem(&r), (StatusCode::GONE, Some("invite_expired")));
    let r = core.get("/invites/AbCdEfGhIjKl", d).await;
    assert_eq!(problem(&r), (StatusCode::NOT_FOUND, Some("not_found")));
    let r = accept(&core, "AbCdEfGhIjKl", d).await;
    assert_eq!(problem(&r), (StatusCode::NOT_FOUND, Some("not_found")));
    for bad in ["short", "AbCdEfGhIjK!", "AbCdEfGhIjKlM"] {
        let r = core.get(&format!("/invites/{bad}"), d).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{bad}");
        let r = accept(&core, bad, d).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{bad}");
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn accepting_joins_counts_a_use_and_delivers_frames(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let d = core.user("dave").await;
    let code = code_of(&invite(&core, t.space, t.b, None).await);
    let mut frames = core.frames(&[t.a, t.b, t.c, d]).await;
    let r = accept(&core, &code, d).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(r.body["space_id"], json!(t.space));
    assert_eq!(r.body["kind"], json!("server"));
    assert_eq!(uses(&core, &code).await, 1);
    for u in [t.a, t.b, t.c] {
        assert_eq!(types(&frames.drain(u).await), ["member.updated"]);
    }
    let got = frames.drain(d).await;
    assert_eq!(types(&got), ["member.updated", "space.updated"]);
    assert_eq!(got[0]["data"]["member"]["user_id"], json!(d));
    assert_eq!(
        core.count("SELECT count(*) FROM members").await,
        4,
        "un seul membre ajouté"
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_member_accepting_gets_ok_even_when_inactive_and_no_use_is_counted(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let expired = code_of(&invite(&core, t.space, t.b, None).await);
    expire(&core, &expired).await;
    let revoked = code_of(&invite(&core, t.space, t.b, None).await);
    core.call(
        "DELETE",
        &format!("/servers/{}/invites/{revoked}", t.space),
        t.b,
        None,
    )
    .await;
    let exhausted = code_of(&invite(&core, t.space, t.b, Some(json!({ "max_uses": 1 }))).await);
    sqlx::query("UPDATE invites SET uses = 1 WHERE code = $1")
        .bind(&exhausted)
        .execute(&core.pool)
        .await
        .unwrap();
    let mut frames = core.frames(&[t.a, t.b]).await;
    for (code, before) in [(&expired, 0), (&revoked, 0), (&exhausted, 1)] {
        let r = accept(&core, code, t.b).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
        assert_eq!(r.body["space_id"], json!(t.space));
        assert_eq!(uses(&core, code).await, before);
    }
    frames.none(t.a).await;
    frames.none(t.b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn expired_revoked_and_exhausted_links_give_the_same_gone_body(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let d = core.user("dave").await;
    let expired = code_of(&invite(&core, t.space, t.b, None).await);
    expire(&core, &expired).await;
    let revoked = code_of(&invite(&core, t.space, t.b, None).await);
    core.call(
        "DELETE",
        &format!("/servers/{}/invites/{revoked}", t.space),
        t.b,
        None,
    )
    .await;
    let exhausted = code_of(&invite(&core, t.space, t.b, Some(json!({ "max_uses": 1 }))).await);
    sqlx::query("UPDATE invites SET uses = 1 WHERE code = $1")
        .bind(&exhausted)
        .execute(&core.pool)
        .await
        .unwrap();
    let mut bodies = vec![];
    for code in [&expired, &revoked, &exhausted] {
        let r = accept(&core, code, d).await;
        assert_eq!(problem(&r), (StatusCode::GONE, Some("invite_expired")));
        let p = core.get(&format!("/invites/{code}"), d).await;
        assert_eq!(p.status, StatusCode::GONE);
        assert_eq!(p.body, r.body);
        bodies.push(r.body);
    }
    assert!(bodies.windows(2).all(|w| w[0] == w[1]));
    assert_eq!(core.count("SELECT count(*) FROM members").await, 3);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn an_inactive_link_wins_over_a_full_server(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let d = core.user("dave").await;
    let code = code_of(&invite(&core, t.space, t.b, None).await);
    fill_members(&core, t.space, 997).await;
    expire(&core, &code).await;
    let r = accept(&core, &code, d).await;
    assert_eq!(problem(&r), (StatusCode::GONE, Some("invite_expired")));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn two_acceptances_of_a_single_use_link_enter_one(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let d = core.user("dave").await;
    let e = core.user("erin").await;
    let code = code_of(&invite(&core, t.space, t.b, Some(json!({ "max_uses": 1 }))).await);
    let (x, y) = tokio::join!(accept(&core, &code, d), accept(&core, &code, e));
    let mut got = [x.status, y.status];
    got.sort();
    assert_eq!(got, [StatusCode::CREATED, StatusCode::GONE]);
    let gone = if x.status == StatusCode::GONE { &x } else { &y };
    assert_eq!(gone.body["code"], json!("invite_expired"));
    assert_eq!(uses(&core, &code).await, 1);
    assert_eq!(core.count("SELECT count(*) FROM members").await, 4);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_thousand_and_first_member_is_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let d = core.user("dave").await;
    let code = code_of(&invite(&core, t.space, t.b, None).await);
    fill_members(&core, t.space, 996).await;
    let r = accept(&core, &code, d).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let e = core.user("erin").await;
    let r = accept(&core, &code, e).await;
    assert_eq!(problem(&r), (StatusCode::CONFLICT, Some("space_full")));
    assert_eq!(uses(&core, &code).await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_user_at_99_servers_enters_through_one_of_two_links(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    let x = core.user("xavier").await;
    let mut codes = vec![];
    for (owner, name) in [(a, "Un"), (b, "Deux")] {
        let r = core
            .call("POST", "/servers", owner, Some(json!({ "name": name })))
            .await;
        let space: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
        codes.push(code_of(&invite(&core, space, owner, None).await));
    }
    fill_servers(&core, x, 99).await;
    let (r1, r2) = tokio::join!(accept(&core, &codes[0], x), accept(&core, &codes[1], x));
    let mut got = [r1.status, r2.status];
    got.sort();
    assert_eq!(got, [StatusCode::CREATED, StatusCode::CONFLICT]);
    let refused = if r1.status == StatusCode::CONFLICT {
        &r1
    } else {
        &r2
    };
    assert_eq!(refused.body["code"], json!("server_limit_reached"));
    assert_eq!(core.count("SELECT sum(uses)::bigint FROM invites").await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn link_and_direct_add_refuse_a_full_server_the_same_way(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let d = core.user("dave").await;
    let e = core.user("erin").await;
    core.make_friends(t.a, e, "erin").await;
    let code = code_of(&invite(&core, t.space, t.b, None).await);
    fill_members(&core, t.space, 997).await;
    let by_link = accept(&core, &code, d).await;
    let direct = core
        .call(
            "POST",
            &format!("/spaces/{}/members", t.space),
            t.a,
            Some(json!({ "user_id": e })),
        )
        .await;
    assert_eq!(
        problem(&by_link),
        (StatusCode::CONFLICT, Some("space_full"))
    );
    assert_eq!(by_link.status, direct.status);
    assert_eq!(by_link.body, direct.body);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn revocation_closes_the_link_and_is_replayable(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let d = core.user("dave").await;
    let code = code_of(&invite(&core, t.space, t.b, None).await);
    let path = format!("/servers/{}/invites/{code}", t.space);
    let r = core.call("DELETE", &path, t.a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let revoked: String =
        sqlx::query_scalar("SELECT revoked_at::text FROM invites WHERE code = $1")
            .bind(&code)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    let r = core.call("DELETE", &path, t.b, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let again: String = sqlx::query_scalar("SELECT revoked_at::text FROM invites WHERE code = $1")
        .bind(&code)
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(revoked, again, "aucune écriture au rejeu");
    let r = accept(&core, &code, d).await;
    assert_eq!(problem(&r), (StatusCode::GONE, Some("invite_expired")));
    // Lien inconnu ou d'un autre serveur : 404.
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{}/invites/AbCdEfGhIjKl", t.space),
            t.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn only_owner_or_creator_revokes(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let code = code_of(&invite(&core, t.space, t.b, None).await);
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{}/invites/{code}", t.space),
            t.c,
            None,
        )
        .await;
    assert_eq!(
        problem(&r),
        (StatusCode::FORBIDDEN, Some("permission_denied"))
    );
    let revoked: Option<String> =
        sqlx::query_scalar("SELECT revoked_at::text FROM invites WHERE code = $1")
            .bind(&code)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert!(revoked.is_none());
    // Le lien d'un autre serveur : 404 depuis ce serveur.
    let other = core
        .call("POST", "/servers", t.c, Some(json!({ "name": "Autre" })))
        .await;
    let other: Uuid = other.body["space_id"].as_str().unwrap().parse().unwrap();
    let r = core
        .call(
            "DELETE",
            &format!("/servers/{other}/invites/{code}"),
            t.c,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

/// Acceptations, ajouts directs et envois en parallèle, 50 tours : ni `5xx`, ni blocage.
#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_accept_add_and_send_never_fail_nor_block(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let code = code_of(&invite(&core, t.space, t.b, None).await);
    let mut newcomers = vec![];
    let mut friends = vec![];
    for i in 0..50 {
        newcomers.push(core.user(&format!("joiner{i}")).await);
        let name = format!("friend{i}");
        let f = core.user(&name).await;
        core.make_friends(t.b, f, &name).await;
        friends.push(f);
    }
    let add_path = format!("/spaces/{}/members", t.space);
    for i in 0..50 {
        let round = async {
            tokio::join!(
                accept(&core, &code, newcomers[i]),
                core.call(
                    "POST",
                    &add_path,
                    t.b,
                    Some(json!({ "user_id": friends[i] })),
                ),
                core.say(t.c, t.conv, "x"),
            )
        };
        let (acc, add, say) = tokio::time::timeout(Duration::from_secs(20), round)
            .await
            .unwrap_or_else(|_| panic!("tour {i} bloqué"));
        assert_eq!(acc.status, StatusCode::CREATED, "tour {i}: {:?}", acc.body);
        assert_eq!(add.status, StatusCode::CREATED, "tour {i}: {:?}", add.body);
        assert_eq!(say.status, StatusCode::CREATED, "tour {i}: {:?}", say.body);
    }
    assert_eq!(uses(&core, &code).await, 50);
    assert_eq!(core.count("SELECT count(*) FROM members").await, 3 + 100);
}
