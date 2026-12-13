//! Tests d'intégration de `core` : gestion des membres d'un groupe (E03-REQ-04 à 11, 16 à 26, 37,
//! 39, 40 ; E01-REQ-31, 33, 45). Harnais dans `support`.

mod support;

use std::time::Duration;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

fn code(r: &Reply) -> (StatusCode, Option<&str>) {
    (r.status, r.body["code"].as_str())
}

fn members_path(space: Uuid) -> String {
    format!("/spaces/{space}/members")
}

/// Un utilisateur ami de `a`.
async fn friend_of(core: &Core, a: Uuid, name: &str) -> Uuid {
    let user = core.user(name).await;
    core.make_friends(a, user, name).await;
    user
}

async fn add(core: &Core, actor: Uuid, space: Uuid, user: Uuid) -> Reply {
    core.call(
        "POST",
        &members_path(space),
        actor,
        Some(json!({ "user_id": user })),
    )
    .await
}

async fn nickname(core: &Core, actor: Uuid, space: Uuid, target: Uuid, value: Value) -> Reply {
    core.call(
        "PUT",
        &format!("/spaces/{space}/members/{target}/nickname"),
        actor,
        Some(json!({ "nickname": value })),
    )
    .await
}

async fn audit_rows(core: &Core) -> i64 {
    core.count("SELECT count(*) FROM audit_log").await
}

async fn member_count(core: &Core, space: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM members WHERE space_id = $1")
        .bind(space)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn admin_of(core: &Core, space: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT admin_id FROM groups WHERE space_id = $1")
        .bind(space)
        .fetch_optional(&core.pool)
        .await
        .unwrap()
}

fn kinds(frames: &[Value]) -> Vec<&str> {
    frames.iter().map(|f| f["type"].as_str().unwrap()).collect()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn add_creates_member_and_notifies_everyone(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let d = friend_of(&core, t.a, "dave").await;
    let mut frames = core.frames(&[t.a, t.b, t.c, d]).await;
    let r = add(&core, t.a, t.space, d).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(r.body["user_id"], json!(d));
    assert_eq!(r.body["username"], json!("dave"));
    assert_eq!(r.body["is_admin"], json!(false));
    assert!(r.body.get("presence").is_none());
    for user in [t.a, t.b, t.c] {
        let f = frames.drain(user).await;
        assert_eq!(kinds(&f), ["member.updated"]);
        assert_eq!(f[0]["data"]["member"], r.body);
    }
    let f = frames.drain(d).await;
    assert_eq!(kinds(&f), ["member.updated", "space.updated"]);
    assert_eq!(f[1]["data"]["space"]["member_count"], json!(4));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn add_of_a_non_friend_or_blocked_friend_is_refused_the_same(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let e = friend_of(&core, t.a, "erin").await;
    core.call("PUT", &format!("/blocks/{e}"), t.a, None).await;
    let mut frames = core.frames(&[t.a, t.b, t.c, t.t, e]).await;
    let stranger = add(&core, t.a, t.space, t.t).await;
    let blocked = add(&core, t.a, t.space, e).await;
    assert_eq!(
        code(&stranger),
        (StatusCode::FORBIDDEN, Some("member_add_refused"))
    );
    assert_eq!(stranger.body, blocked.body);
    assert_eq!(member_count(&core, t.space).await, 3);
    for user in [t.a, t.b, t.c, t.t, e] {
        frames.none(user).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_adds_to_a_group_of_nine_give_one_201_and_one_space_full(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let mut ids = vec![];
    for i in 0..8 {
        ids.push(friend_of(&core, a, &format!("friend{i}")).await);
    }
    let r = core
        .call("POST", "/groups", a, Some(json!({ "member_ids": ids })))
        .await;
    let space: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
    let d = friend_of(&core, a, "dave").await;
    let e = friend_of(&core, a, "erin").await;
    let (x, y) = tokio::join!(add(&core, a, space, d), add(&core, a, space, e));
    let mut got = [code(&x), code(&y)];
    got.sort();
    assert_eq!(
        got,
        [
            (StatusCode::CREATED, None),
            (StatusCode::CONFLICT, Some("space_full"))
        ]
    );
    assert_eq!(member_count(&core, space).await, 10);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn add_of_a_member_or_self_is_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let r = add(&core, t.a, t.space, t.b).await;
    assert_eq!(code(&r), (StatusCode::CONFLICT, Some("already_member")));
    let r = add(&core, t.a, t.space, t.a).await;
    assert_eq!(
        code(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
    );
    // Un non-membre reçoit 404 avant tout autre contrôle.
    let r = add(&core, t.t, t.space, t.t).await;
    assert_eq!(code(&r), (StatusCode::NOT_FOUND, Some("not_found")));
    assert_eq!(member_count(&core, t.space).await, 3);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn add_policy_gates_member_adds(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let f = friend_of(&core, t.b, "fred").await;
    let before = audit_rows(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c, f]).await;
    let r = add(&core, t.b, t.space, f).await;
    assert_eq!(code(&r), (StatusCode::FORBIDDEN, Some("permission_denied")));
    // E03-REQ-16 : réglage réservé à l'admin ; valeur invalide.
    let path = format!("/groups/{}", t.space);
    let r = core
        .call(
            "PATCH",
            &path,
            t.b,
            Some(json!({ "add_policy": "all_members" })),
        )
        .await;
    assert_eq!(code(&r), (StatusCode::FORBIDDEN, Some("permission_denied")));
    let r = core
        .call("PATCH", &path, t.a, Some(json!({ "add_policy": "nobody" })))
        .await;
    assert_eq!(
        code(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
    );
    let r = core
        .call(
            "PATCH",
            &path,
            t.t,
            Some(json!({ "add_policy": "all_members" })),
        )
        .await;
    assert_eq!(code(&r), (StatusCode::NOT_FOUND, Some("not_found")));
    for user in [t.a, t.b, t.c, f] {
        frames.none(user).await;
    }
    let r = core
        .call(
            "PATCH",
            &path,
            t.a,
            Some(json!({ "add_policy": "all_members" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["group"]["add_policy"], json!("all_members"));
    for user in [t.a, t.b, t.c] {
        let f = frames.drain(user).await;
        assert_eq!(kinds(&f), ["space.updated"]);
    }
    let r = add(&core, t.b, t.space, f).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(audit_rows(&core).await, before);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn new_member_reads_the_whole_history(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    for text in ["un", "deux", "trois"] {
        assert_eq!(
            core.say(t.b, t.conv, text).await.status,
            StatusCode::CREATED
        );
    }
    let d = friend_of(&core, t.a, "dave").await;
    assert_eq!(
        add(&core, t.a, t.space, d).await.status,
        StatusCode::CREATED
    );
    let r = core
        .get(&format!("/conversations/{}/messages", t.conv), d)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["messages"].as_array().unwrap().len(), 3);
    let r = core
        .get(&format!("/conversations/{}/changes?after_seq=0", t.conv), d)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["messages"].as_array().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn nicknames_are_set_by_self_or_admin_only(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = nickname(&core, t.b, t.space, t.b, json!("  Bobby  ")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["nickname"], json!("Bobby"));
    for user in [t.a, t.b, t.c] {
        let f = frames.drain(user).await;
        assert_eq!(kinds(&f), ["member.updated"]);
        assert_eq!(f[0]["data"]["member"]["nickname"], json!("Bobby"));
    }
    let r = nickname(&core, t.a, t.space, t.c, json!("Caro")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(frames.drain(t.b).await.len(), 1);
    // E03-REQ-19.
    let r = nickname(&core, t.b, t.space, t.c, json!("x")).await;
    assert_eq!(code(&r), (StatusCode::FORBIDDEN, Some("permission_denied")));
    let r = nickname(&core, t.b, t.space, t.t, json!("x")).await;
    assert_eq!(code(&r), (StatusCode::FORBIDDEN, Some("permission_denied")));
    let r = nickname(&core, t.a, t.space, t.t, json!("x")).await;
    assert_eq!(code(&r), (StatusCode::NOT_FOUND, Some("not_found")));
    for bad in [
        json!(""),
        json!("   "),
        json!("x".repeat(33)),
        json!("a\u{7}b"),
    ] {
        let r = nickname(&core, t.b, t.space, t.b, bad).await;
        assert_eq!(
            code(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
        );
    }
    let ok = nickname(&core, t.b, t.space, t.b, json!("é".repeat(32))).await;
    assert_eq!(ok.status, StatusCode::OK);
    frames.drain(t.a).await;
    let r = nickname(&core, t.b, t.space, t.b, Value::Null).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["nickname"], Value::Null);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn exclusion_removes_access_keeps_messages_and_is_audited(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    assert_eq!(
        core.say(t.c, t.conv, "salut").await.status,
        StatusCode::CREATED
    );
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/{}", t.space, t.c),
            t.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    for user in [t.a, t.b] {
        let f = frames.drain(user).await;
        assert_eq!(kinds(&f), ["member.left"]);
        assert_eq!(f[0]["data"], json!({ "space_id": t.space, "user_id": t.c }));
    }
    let f = frames.drain(t.c).await;
    assert_eq!(kinds(&f), ["space.removed"]);
    assert_eq!(f[0]["data"], json!({ "space_id": t.space }));
    let (n, target): (i64, Option<Uuid>) = sqlx::query_as(
        "SELECT count(*), (array_agg(target_user_id))[1] FROM audit_log WHERE action = 'member.excluded' AND actor_id = $1",
    )
    .bind(t.a)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!((n, target), (1, Some(t.c)));
    for path in [
        format!("/conversations/{}/messages", t.conv),
        format!("/spaces/{}", t.space),
        members_path(t.space),
    ] {
        let r = core.get(&path, t.c).await;
        assert_eq!(
            code(&r),
            (StatusCode::NOT_FOUND, Some("not_found")),
            "{path}"
        );
    }
    assert_eq!(
        core.count("SELECT count(*) FROM messages WHERE content = 'salut'")
            .await,
        1
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn exclusion_is_reserved_to_the_admin_and_never_self(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/{}", t.space, t.c),
            t.b,
            None,
        )
        .await;
    assert_eq!(code(&r), (StatusCode::FORBIDDEN, Some("permission_denied")));
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/{}", t.space, t.a),
            t.a,
            None,
        )
        .await;
    assert_eq!(
        code(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
    );
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/{}", t.space, t.t),
            t.a,
            None,
        )
        .await;
    assert_eq!(code(&r), (StatusCode::NOT_FOUND, Some("not_found")));
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/pas-un-uuid", t.space),
            t.b,
            None,
        )
        .await;
    assert_eq!(code(&r), (StatusCode::FORBIDDEN, Some("permission_denied")));
    assert_eq!(member_count(&core, t.space).await, 3);
    assert_eq!(audit_rows(&core).await, 0);
    for user in [t.a, t.b, t.c] {
        frames.none(user).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn exclusion_and_send_race_has_two_legal_outcomes(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let mut frames = core.frames(&[t.c]).await;
    let path = format!("/spaces/{}/members/{}", t.space, t.c);
    let (sent, excluded) = tokio::join!(
        core.say(t.c, t.conv, "course"),
        core.call("DELETE", &path, t.a, None)
    );
    assert_eq!(excluded.status, StatusCode::NO_CONTENT);
    let f = frames.drain(t.c).await;
    match sent.status {
        StatusCode::CREATED => {
            assert_eq!(
                core.count("SELECT count(*) FROM messages WHERE content = 'course'")
                    .await,
                1
            );
            assert!(kinds(&f).contains(&"message.created"));
        }
        StatusCode::NOT_FOUND => {
            assert_eq!(
                core.count("SELECT count(*) FROM messages WHERE content = 'course'")
                    .await,
                0
            );
        }
        other => panic!("statut inattendu {other}"),
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn leaving_notifies_and_leaves_the_audit_log_alone(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/me", t.space),
            t.b,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    for user in [t.a, t.c] {
        let f = frames.drain(user).await;
        assert_eq!(kinds(&f), ["member.left"]);
        assert_eq!(f[0]["data"]["user_id"], json!(t.b));
    }
    assert_eq!(kinds(&frames.drain(t.b).await), ["space.removed"]);
    assert_eq!(audit_rows(&core).await, 0);
    assert_eq!(admin_of(&core, t.space).await, Some(t.a));
    // Un non-admin ignore `successor_id`.
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/me?successor_id=zzz", t.space),
            t.c,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn admin_transfer_is_audited_and_validated(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let path = format!("/groups/{}/admin", t.space);
    let r = core
        .call("PUT", &path, t.b, Some(json!({ "user_id": t.c })))
        .await;
    assert_eq!(code(&r), (StatusCode::FORBIDDEN, Some("permission_denied")));
    let r = core
        .call("PUT", &path, t.a, Some(json!({ "user_id": t.t })))
        .await;
    assert_eq!(code(&r), (StatusCode::NOT_FOUND, Some("not_found")));
    assert_eq!(audit_rows(&core).await, 0);
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    // Vers soi-même : 200, aucune ligne, aucune trame.
    let r = core
        .call("PUT", &path, t.a, Some(json!({ "user_id": t.a })))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(audit_rows(&core).await, 0);
    frames.none(t.b).await;
    let r = core
        .call("PUT", &path, t.a, Some(json!({ "user_id": t.b })))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["group"]["admin_id"], json!(t.b));
    assert_eq!(admin_of(&core, t.space).await, Some(t.b));
    for user in [t.a, t.b, t.c] {
        assert_eq!(kinds(&frames.drain(user).await), ["space.updated"]);
    }
    let (n, target): (i64, Option<Uuid>) = sqlx::query_as(
        "SELECT count(*), (array_agg(target_user_id))[1] FROM audit_log WHERE action = 'admin.transferred' AND actor_id = $1",
    )
    .bind(t.a)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!((n, target), (1, Some(t.b)));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn succession_picks_the_oldest_or_the_given_successor(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    // Le plus grand `user_id` des deux, mais le `joined_at` le plus ancien : il gagne.
    let oldest = t.b.max(t.c);
    sqlx::query(
        "UPDATE members SET joined_at = joined_at - interval '1 day' WHERE space_id = $1 AND user_id = $2",
    )
    .bind(t.space)
    .bind(oldest)
    .execute(&core.pool)
    .await
    .unwrap();
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/me", t.space),
            t.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(admin_of(&core, t.space).await, Some(oldest));
    for user in [t.b, t.c] {
        let f = frames.drain(user).await;
        assert_eq!(kinds(&f), ["member.left", "space.updated"]);
        assert_eq!(f[1]["data"]["space"]["group"]["admin_id"], json!(oldest));
    }
    assert_eq!(kinds(&frames.drain(t.a).await), ["space.removed"]);
    assert_eq!(audit_rows(&core).await, 0);

    // Égalité de `joined_at` : le plus petit `user_id` gagne.
    let wa = core.user("wal").await;
    let wb = friend_of(&core, wa, "wim").await;
    let wc = friend_of(&core, wa, "wyn").await;
    let r = core
        .call(
            "POST",
            "/groups",
            wa,
            Some(json!({ "member_ids": [wb, wc] })),
        )
        .await;
    let wspace: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
    let r = core
        .call("DELETE", &format!("/spaces/{wspace}/members/me"), wa, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(admin_of(&core, wspace).await, Some(wb.min(wc)));

    // Avec un successeur fourni.
    let ua = core.user("uma").await;
    let ub = friend_of(&core, ua, "ugo").await;
    let uc = friend_of(&core, ua, "una").await;
    let ut = core.user("uto").await;
    let r = core
        .call(
            "POST",
            "/groups",
            ua,
            Some(json!({ "member_ids": [ub, uc] })),
        )
        .await;
    let u = Trio {
        a: ua,
        b: ub,
        c: uc,
        t: ut,
        space: r.body["space_id"].as_str().unwrap().parse().unwrap(),
        conv: r.body["conversation_id"].as_str().unwrap().parse().unwrap(),
    };
    let other = u.b.max(u.c);
    for bad in [u.t.to_string(), "pas-un-uuid".into(), u.a.to_string()] {
        let r = core
            .call(
                "DELETE",
                &format!("/spaces/{}/members/me?successor_id={bad}", u.space),
                u.a,
                None,
            )
            .await;
        assert_eq!(
            code(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
        );
        assert_eq!(member_count(&core, u.space).await, 3);
        assert_eq!(admin_of(&core, u.space).await, Some(u.a));
    }
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/me?successor_id={other}", u.space),
            u.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(admin_of(&core, u.space).await, Some(other));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn last_two_members_leaving_together_delete_the_group_and_keep_the_audit(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    core.say(t.a, t.conv, "bonjour").await;
    sqlx::query(
        "INSERT INTO read_markers (conversation_id, user_id, last_read_seq) VALUES ($1, $2, 1)",
    )
    .bind(t.conv)
    .bind(t.a)
    .execute(&core.pool)
    .await
    .unwrap();
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/{}", t.space, t.c),
            t.a,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let me_path = format!("/spaces/{}/members/me", t.space);
    let (x, y) = tokio::join!(
        core.call("DELETE", &me_path, t.a, None),
        core.call("DELETE", &me_path, t.b, None)
    );
    assert_eq!(
        (x.status, y.status),
        (StatusCode::NO_CONTENT, StatusCode::NO_CONTENT)
    );
    for sql in [
        "SELECT count(*) FROM spaces",
        "SELECT count(*) FROM groups",
        "SELECT count(*) FROM members",
        "SELECT count(*) FROM conversations",
        "SELECT count(*) FROM messages",
        "SELECT count(*) FROM read_markers",
        "SELECT count(*) FROM latency_samples",
    ] {
        assert_eq!(core.count(sql).await, 0, "{sql}");
    }
    assert_eq!(audit_rows(&core).await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn members_list_carries_presence_or_null(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    nickname(&core, t.b, t.space, t.b, json!("Bobby")).await;
    let r = core.get(&members_path(t.space), t.b).await;
    assert_eq!(r.status, StatusCode::OK);
    let list = r.body["members"].as_array().unwrap();
    assert_eq!(list.len(), 3);
    for m in list {
        assert_eq!(m["presence"], Value::Null);
        assert_eq!(m["is_admin"], json!(m["user_id"] == json!(t.a)));
    }
    let bob = list.iter().find(|m| m["user_id"] == json!(t.b)).unwrap();
    assert_eq!(bob["username"], json!("bob"));
    assert_eq!(bob["nickname"], json!("Bobby"));
    assert!(bob["joined_at"].as_str().unwrap().ends_with('Z'));

    core.responder(&[(t.a, "online"), (t.b, "away"), (t.c, "offline")])
        .await;
    let r = core.get(&members_path(t.space), t.b).await;
    let list = r.body["members"].as_array().unwrap();
    let status =
        |u: Uuid| list.iter().find(|m| m["user_id"] == json!(u)).unwrap()["presence"].clone();
    assert_eq!(status(t.a), json!("online"));
    assert_eq!(status(t.b), json!("away"));
    assert_eq!(status(t.c), json!("offline"));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn members_list_without_responder_answers_null_within_three_seconds(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let started = std::time::Instant::now();
    let r = core.get(&members_path(t.space), t.b).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(
        r.body["members"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["presence"].is_null())
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn presence_reaches_co_members_once_and_stops_after_leaving(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    // E01-REQ-33 et E01-REQ-31 : C n'est pas ami de B ; A est ami et co-membre de C.
    core.presence_changed(t.c, "offline").await;
    let expected =
        json!({ "type": "presence.updated", "data": { "user_id": t.c, "status": "offline" } });
    assert_eq!(frames.drain(t.b).await, std::slice::from_ref(&expected));
    assert_eq!(frames.drain(t.a).await, [expected]);
    frames.none(t.c).await;
    // E01-REQ-45 : B parti n'est plus co-membre de C.
    let r = core
        .call(
            "DELETE",
            &format!("/spaces/{}/members/me", t.space),
            t.b,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    frames.drain(t.b).await;
    frames.drain(t.a).await;
    core.presence_changed(t.c, "away").await;
    frames.none(t.b).await;
    assert_eq!(frames.drain(t.a).await.len(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_add_exclude_and_sends_never_deadlock(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let b = friend_of(&core, a, "bob").await;
    let c = friend_of(&core, a, "carol").await;
    let d = friend_of(&core, a, "dave").await;
    for round in 0..50 {
        let r = core
            .call("POST", "/groups", a, Some(json!({ "member_ids": [b, c] })))
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "round {round}");
        let space: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
        let conv: Uuid = r.body["conversation_id"].as_str().unwrap().parse().unwrap();
        let path = format!("/spaces/{space}/members/{c}");
        let (added, excluded, from_b, from_c) = tokio::join!(
            add(&core, a, space, d),
            core.call("DELETE", &path, a, None),
            core.say(b, conv, "b"),
            core.say(c, conv, "c"),
        );
        assert_eq!(added.status, StatusCode::CREATED, "round {round}");
        assert_eq!(excluded.status, StatusCode::NO_CONTENT, "round {round}");
        assert_eq!(from_b.status, StatusCode::CREATED, "round {round}");
        assert!(
            matches!(from_c.status, StatusCode::CREATED | StatusCode::NOT_FOUND),
            "round {round}: {:?}",
            from_c.status
        );
    }
}
