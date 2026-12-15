//! Tests d'intégration de `core` : muet, exclusion et bannissement (E05-REQ-21, 22, 25, 34 à 50,
//! 66 ; INV-1, INV-2, INV-6, INV-8).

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

fn denied() -> (StatusCode, Option<&'static str>) {
    (StatusCode::FORBIDDEN, Some("permission_denied"))
}

fn banned() -> (StatusCode, Option<&'static str>) {
    (StatusCode::FORBIDDEN, Some("banned"))
}

fn missing() -> (StatusCode, Option<&'static str>) {
    (StatusCode::NOT_FOUND, Some("not_found"))
}

fn self_target() -> (StatusCode, Option<&'static str>) {
    (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
}

fn types(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .map(|f| f["type"].as_str().unwrap().to_owned())
        .collect()
}

/// « Club » : B et D portent un rôle de position 2 avec les trois droits de sanction ; D est ami
/// de A et membre. Rend `(club, d)`.
async fn setup(core: &Core) -> (Club, Uuid) {
    let t = club(core).await;
    let d = core.user("dave").await;
    core.make_friends(t.a, d, "dave").await;
    let r = core
        .call(
            "POST",
            &format!("/spaces/{}/members", t.space),
            t.a,
            Some(json!({ "user_id": d })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let mut mod_role = Value::Null;
    for (name, perms) in [
        (
            "mod",
            json!(["mute_members", "kick_members", "ban_members"]),
        ),
        ("pad", json!([])),
    ] {
        let r = core
            .call(
                "POST",
                &format!("/servers/{}/roles", t.space),
                t.a,
                Some(json!({ "name": name, "permissions": perms })),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
        if name == "mod" {
            mod_role = r.body["role_id"].clone();
        }
    }
    for u in [t.b, d] {
        let r = core
            .call(
                "PUT",
                &format!("/spaces/{}/members/{u}/roles", t.space),
                t.a,
                Some(json!({ "role_ids": [mod_role] })),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    }
    (t, d)
}

async fn mute(core: &Core, space: Uuid, actor: Uuid, target: Uuid, seconds: Value) -> Reply {
    core.call(
        "PUT",
        &format!("/spaces/{space}/members/{target}/mute"),
        actor,
        Some(json!({ "duration_seconds": seconds })),
    )
    .await
}

async fn unmute(core: &Core, space: Uuid, actor: Uuid, target: Uuid) -> Reply {
    core.call(
        "DELETE",
        &format!("/spaces/{space}/members/{target}/mute"),
        actor,
        None,
    )
    .await
}

async fn ban(core: &Core, space: Uuid, actor: Uuid, target: Uuid) -> Reply {
    core.call(
        "PUT",
        &format!("/spaces/{space}/bans/{target}"),
        actor,
        None,
    )
    .await
}

async fn unban(core: &Core, space: Uuid, actor: Uuid, target: Uuid) -> Reply {
    core.call(
        "DELETE",
        &format!("/spaces/{space}/bans/{target}"),
        actor,
        None,
    )
    .await
}

async fn kick(core: &Core, space: Uuid, actor: Uuid, target: Uuid) -> Reply {
    core.call(
        "DELETE",
        &format!("/spaces/{space}/members/{target}"),
        actor,
        None,
    )
    .await
}

async fn new_invite(core: &Core, space: Uuid) -> (String, Uuid) {
    let r = core
        .call(
            "POST",
            &format!("/servers/{space}/invites"),
            owner_of(core, space).await,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    (r.body["code"].as_str().unwrap().to_owned(), space)
}

async fn owner_of(core: &Core, space: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT owner_id FROM servers WHERE space_id = $1")
        .bind(space)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn accept(core: &Core, code: &str, user: Uuid) -> Reply {
    core.call("POST", &format!("/invites/{code}/accept"), user, None)
        .await
}

async fn audit_count(core: &Core, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = $1")
        .bind(action)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn is_member(core: &Core, space: Uuid, user: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM members WHERE space_id = $1 AND user_id = $2)")
        .bind(space)
        .bind(user)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn is_banned(core: &Core, space: Uuid, user: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM bans WHERE space_id = $1 AND user_id = $2)")
        .bind(space)
        .bind(user)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn expire_mute(core: &Core, space: Uuid, user: Uuid) {
    sqlx::query(
        "UPDATE members SET muted_until = now() - interval '1 minute' \
         WHERE space_id = $1 AND user_id = $2",
    )
    .bind(space)
    .bind(user)
    .execute(&core.pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_moderator_mutes_and_every_member_hears_it(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, d) = setup(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c, d]).await;
    let r = mute(&core, t.space, t.b, t.c, json!(300)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["user_id"], json!(t.c));
    assert!(r.body["muted_until"].as_str().unwrap().ends_with('Z'));
    let secs: f64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM muted_until - now())::float8 FROM members \
         WHERE space_id = $1 AND user_id = $2",
    )
    .bind(t.space)
    .bind(t.c)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert!((290.0..=300.0).contains(&secs), "{secs}");
    for u in [t.a, t.b, t.c, d] {
        let got = frames.drain(u).await;
        assert_eq!(types(&got), ["member.updated"]);
        assert_eq!(got[0]["data"]["member"], r.body);
    }
    // E05-REQ-41 : un nouveau mute remplace l'échéance.
    mute(&core, t.space, t.b, t.c, json!(3600)).await;
    let r = mute(&core, t.space, t.b, t.c, json!(300)).await;
    assert_eq!(r.status, StatusCode::OK);
    let secs: f64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM muted_until - now())::float8 FROM members \
         WHERE space_id = $1 AND user_id = $2",
    )
    .bind(t.space)
    .bind(t.c)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert!(secs <= 300.0, "{secs}");
    // E05-REQ-66 : détails de la ligne d'audit.
    let details: Value = sqlx::query_scalar(
        "SELECT details FROM audit_log WHERE action = 'member.muted' ORDER BY id LIMIT 1",
    )
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!(details["duration_seconds"], json!(300));
    assert!(details["muted_until"].as_str().unwrap().ends_with('Z'));
    assert_eq!(audit_count(&core, "member.muted").await, 3);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_duration_outside_the_list_is_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    for bad in [json!(120), json!(null), json!("300"), json!(300.5)] {
        let r = mute(&core, t.space, t.b, t.c, bad).await;
        assert_eq!(
            problem(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
        );
    }
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/mute", t.space, t.c),
            t.b,
            Some(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(audit_count(&core, "member.muted").await, 0);
    let r = core.get(&format!("/spaces/{}/members", t.space), t.a).await;
    assert!(
        r.body["members"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["muted_until"].is_null())
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_muted_member_cannot_write_but_can_read_and_delete(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    let r = core.say(t.c, t.conv, "avant").await;
    assert_eq!(r.status, StatusCode::CREATED);
    let own = r.body["id"].as_str().unwrap().to_owned();
    let r = core.say(t.c, t.conv, "à effacer").await;
    let doomed = r.body["id"].as_str().unwrap().to_owned();
    mute(&core, t.space, t.b, t.c, json!(300)).await;
    let mut frames = core.frames(&[t.c]).await;

    let r = core.say(t.c, t.conv, "muet").await;
    assert_eq!(problem(&r), (StatusCode::FORBIDDEN, Some("member_muted")));
    assert!(r.body["muted_until"].as_str().unwrap().ends_with('Z'));
    let r = core
        .call(
            "PATCH",
            &format!("/conversations/{}/messages/{own}", t.conv),
            t.c,
            Some(json!({ "content": "édité" })),
        )
        .await;
    assert_eq!(problem(&r), (StatusCode::FORBIDDEN, Some("member_muted")));

    // E05-REQ-37 : lecture, suppression, réception.
    let r = core
        .get(&format!("/conversations/{}/messages", t.conv), t.c)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = core
        .call(
            "DELETE",
            &format!("/conversations/{}/messages/{doomed}", t.conv),
            t.c,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    frames.drain(t.c).await;
    let r = core.say(t.b, t.conv, "salut").await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert!(types(&frames.drain(t.c).await).contains(&"message.created".to_owned()));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_muted_member_typing_is_dropped(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    let mut frames = core.frames(&[t.a, t.b]).await;
    let typing = |user: Uuid| {
        json!({ "user_id": user, "conversation_id": t.conv })
            .to_string()
            .into()
    };
    core.nats
        .publish("gateway.typing.started", typing(t.c))
        .await
        .unwrap();
    assert_eq!(frames.next(t.a).await["type"], "typing.started");
    frames.drain(t.b).await;
    mute(&core, t.space, t.b, t.c, json!(300)).await;
    frames.drain(t.a).await;
    frames.drain(t.b).await;
    core.nats
        .publish("gateway.typing.started", typing(t.c))
        .await
        .unwrap();
    frames.none(t.a).await;
    frames.none(t.b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn an_elapsed_mute_no_longer_counts(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    mute(&core, t.space, t.b, t.c, json!(300)).await;
    assert_eq!(
        core.say(t.c, t.conv, "non").await.status,
        StatusCode::FORBIDDEN
    );
    expire_mute(&core, t.space, t.c).await;
    assert_eq!(
        core.say(t.c, t.conv, "oui").await.status,
        StatusCode::CREATED
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unmuting_is_audited_and_idempotent(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, d) = setup(&core).await;
    // C non muet : aucune ligne, aucune trame.
    let mut frames = core.frames(&[t.a, t.b, t.c, d]).await;
    assert_eq!(
        unmute(&core, t.space, t.b, t.c).await.status,
        StatusCode::NO_CONTENT
    );
    frames.none(t.a).await;
    assert_eq!(audit_count(&core, "member.unmuted").await, 0);

    mute(&core, t.space, t.b, t.c, json!(3600)).await;
    frames.drain(t.a).await;
    assert_eq!(
        unmute(&core, t.space, t.b, t.c).await.status,
        StatusCode::NO_CONTENT
    );
    let got = frames.drain(t.a).await;
    assert_eq!(types(&got), ["member.updated"]);
    assert!(got[0]["data"]["member"]["muted_until"].is_null());
    assert_eq!(audit_count(&core, "member.unmuted").await, 1);
    assert_eq!(
        core.say(t.c, t.conv, "libre").await.status,
        StatusCode::CREATED
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unmuting_an_elapsed_mute_is_a_no_op(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, d) = setup(&core).await;
    mute(&core, t.space, t.b, t.c, json!(300)).await;
    let mut frames = core.frames(&[t.a, t.b, t.c, d]).await;
    expire_mute(&core, t.space, t.c).await;
    assert_eq!(
        unmute(&core, t.space, t.b, t.c).await.status,
        StatusCode::NO_CONTENT
    );
    frames.none(t.a).await;
    assert_eq!(audit_count(&core, "member.unmuted").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn kicking_a_server_member_removes_him_for_good(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, d) = setup(&core).await;
    let mut frames = core.frames(&[t.a, t.b, t.c, d]).await;
    let r = kick(&core, t.space, t.b, t.c).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    for u in [t.a, t.b, d] {
        assert_eq!(types(&frames.drain(u).await), ["member.left"]);
    }
    let got = frames.drain(t.c).await;
    assert_eq!(types(&got), ["space.removed"]);
    assert!(!is_member(&core, t.space, t.c).await);
    assert_eq!(audit_count(&core, "member.excluded").await, 1);
    assert_eq!(
        core.say(t.a, t.conv, "suite").await.status,
        StatusCode::CREATED
    );
    frames.none(t.c).await;
    // E05-REQ-43 : l'exclu revient par un lien actif.
    let (code, _) = new_invite(&core, t.space).await;
    assert_eq!(accept(&core, &code, t.c).await.status, StatusCode::CREATED);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_group_member_with_kick_excludes_a_rank_zero_member(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/permissions", t.space, t.b),
            t.a,
            Some(json!({ "permissions": ["kick_members", "mute_members"] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        kick(&core, t.space, t.b, t.c).await.status,
        StatusCode::NO_CONTENT
    );
    // Rang 1 contre rang 1 : refus (groupe), et l'admin reste hors d'atteinte.
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/permissions", t.space, t.a),
            t.a,
            Some(json!({ "permissions": [] })),
        )
        .await;
    assert_eq!(problem(&r), self_target());
    assert_eq!(
        problem(&mute(&core, t.space, t.b, t.a, json!(300)).await),
        denied()
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn two_rank_one_group_members_cannot_mute_each_other(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    for u in [t.b, t.c] {
        let r = core
            .call(
                "PUT",
                &format!("/spaces/{}/members/{u}/permissions", t.space),
                t.a,
                Some(json!({ "permissions": ["mute_members"] })),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    }
    assert_eq!(
        problem(&mute(&core, t.space, t.b, t.c, json!(300)).await),
        denied()
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_ban_blocks_every_way_back(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    let (code, _) = new_invite(&core, t.space).await;
    let r = core.say(t.c, t.conv, "gardé").await;
    let kept = r.body["id"].as_str().unwrap().to_owned();
    let mut frames = core.frames(&[t.a, t.c]).await;
    assert_eq!(
        ban(&core, t.space, t.b, t.c).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(types(&frames.drain(t.a).await), ["member.left"]);
    assert_eq!(types(&frames.drain(t.c).await), ["space.removed"]);
    assert!(!is_member(&core, t.space, t.c).await);
    let uses: i32 = sqlx::query_scalar("SELECT uses FROM invites WHERE code = $1")
        .bind(&code)
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(problem(&accept(&core, &code, t.c).await), banned());
    let after: i32 = sqlx::query_scalar("SELECT uses FROM invites WHERE code = $1")
        .bind(&code)
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(uses, after);
    // A ajoute C : A et C ne sont pas amis, B l'est : B ajoute.
    let r = core
        .call(
            "POST",
            &format!("/spaces/{}/members", t.space),
            t.b,
            Some(json!({ "user_id": t.c })),
        )
        .await;
    assert_eq!(problem(&r), banned());
    // E05-REQ-50 : les messages restent.
    let state: String = sqlx::query_scalar("SELECT state FROM messages WHERE id = $1::uuid")
        .bind(&kept)
        .fetch_one(&core.pool)
        .await
        .unwrap();
    assert_eq!(state, "sent");
    // Rejoué : une ligne, un audit.
    assert_eq!(
        ban(&core, t.space, t.b, t.c).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(audit_count(&core, "member.banned").await, 1);
    // Lien expiré : `banned` d'abord.
    sqlx::query("UPDATE invites SET expires_at = now() - interval '1 minute' WHERE code = $1")
        .bind(&code)
        .execute(&core.pool)
        .await
        .unwrap();
    assert_eq!(problem(&accept(&core, &code, t.c).await), banned());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_group_refuses_a_banned_user(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let e = core.user("erin").await;
    core.make_friends(t.a, e, "erin").await;
    assert_eq!(
        ban(&core, t.space, t.a, e).await.status,
        StatusCode::NO_CONTENT
    );
    let r = core
        .call(
            "POST",
            &format!("/spaces/{}/members", t.space),
            t.a,
            Some(json!({ "user_id": e })),
        )
        .await;
    assert_eq!(problem(&r), banned());
    assert!(!is_member(&core, t.space, e).await);
    // Bannir un membre d'un groupe le retire.
    assert_eq!(
        ban(&core, t.space, t.a, t.c).await.status,
        StatusCode::NO_CONTENT
    );
    assert!(!is_member(&core, t.space, t.c).await);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn banning_a_stranger_then_lifting_the_ban(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    let (code, _) = new_invite(&core, t.space).await;
    // E05-REQ-46 : un non-membre se bannit.
    assert_eq!(
        ban(&core, t.space, t.b, t.t).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(problem(&accept(&core, &code, t.t).await), banned());
    // E05-REQ-47 : liste.
    let r = core.get(&format!("/spaces/{}/bans", t.space), t.b).await;
    assert_eq!(r.status, StatusCode::OK);
    let bans = r.body["bans"].as_array().unwrap();
    assert_eq!(bans.len(), 1);
    assert_eq!(bans[0]["user_id"], json!(t.t));
    assert_eq!(bans[0]["username"], "tom");
    assert!(bans[0]["created_at"].as_str().unwrap().ends_with('Z'));
    // E05-REQ-48 : levée.
    assert_eq!(
        unban(&core, t.space, t.b, t.t).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(audit_count(&core, "member.unbanned").await, 1);
    assert_eq!(accept(&core, &code, t.t).await.status, StatusCode::CREATED);
    // Levée d'un absent : aucune ligne.
    assert_eq!(
        unban(&core, t.space, t.b, t.c).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(audit_count(&core, "member.unbanned").await, 1);
    assert!(!is_banned(&core, t.space, t.t).await);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn equal_rank_and_the_top_are_out_of_reach(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, d) = setup(&core).await;
    for r in [
        mute(&core, t.space, t.b, d, json!(300)).await,
        kick(&core, t.space, t.b, d).await,
        ban(&core, t.space, t.b, d).await,
        mute(&core, t.space, t.b, t.a, json!(300)).await,
        kick(&core, t.space, t.b, t.a).await,
        ban(&core, t.space, t.b, t.a).await,
        unmute(&core, t.space, t.b, d).await,
    ] {
        assert_eq!(problem(&r), denied());
    }
    assert!(is_member(&core, t.space, d).await);
    assert_eq!(audit_count(&core, "member.muted").await, 0);
    assert_eq!(audit_count(&core, "member.banned").await, 0);
    assert_eq!(audit_count(&core, "member.excluded").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn sanctioning_oneself_is_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    for r in [
        mute(&core, t.space, t.b, t.b, json!(300)).await,
        ban(&core, t.space, t.b, t.b).await,
        kick(&core, t.space, t.b, t.b).await,
    ] {
        assert_eq!(problem(&r), self_target());
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn without_the_right_every_sanction_is_denied(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, d) = setup(&core).await;
    for r in [
        mute(&core, t.space, t.c, d, json!(300)).await,
        unmute(&core, t.space, t.c, d).await,
        kick(&core, t.space, t.c, d).await,
        ban(&core, t.space, t.c, d).await,
        unban(&core, t.space, t.c, d).await,
        core.get(&format!("/spaces/{}/bans", t.space), t.c).await,
    ] {
        assert_eq!(problem(&r), denied());
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_non_member_gets_not_found_first(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    for r in [
        mute(&core, t.space, t.t, t.c, json!(120)).await,
        unmute(&core, t.space, t.t, t.c).await,
        kick(&core, t.space, t.t, t.c).await,
        ban(&core, t.space, t.t, t.t).await,
        unban(&core, t.space, t.t, t.c).await,
        core.get(&format!("/spaces/{}/bans", t.space), t.t).await,
    ] {
        assert_eq!(problem(&r), missing());
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_mute_racing_a_send_never_gives_a_500(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    let (m, s) = tokio::join!(
        mute(&core, t.space, t.b, t.c, json!(300)),
        core.say(t.c, t.conv, "course")
    );
    assert_eq!(m.status, StatusCode::OK);
    assert!(matches!(
        s.status,
        StatusCode::CREATED | StatusCode::FORBIDDEN
    ));
    let r = core.say(t.c, t.conv, "après").await;
    assert_eq!(problem(&r), (StatusCode::FORBIDDEN, Some("member_muted")));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_ban_racing_an_accept_never_leaves_a_banned_member(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    let (code, _) = new_invite(&core, t.space).await;
    for _ in 0..50 {
        let (b, a) = tokio::join!(ban(&core, t.space, t.b, t.c), accept(&core, &code, t.c));
        assert_eq!(b.status, StatusCode::NO_CONTENT, "{:?}", b.body);
        assert!(
            matches!(
                a.status,
                StatusCode::CREATED | StatusCode::OK | StatusCode::FORBIDDEN
            ),
            "{:?}",
            a.body
        );
        assert!(
            !(is_member(&core, t.space, t.c).await && is_banned(&core, t.space, t.c).await),
            "membre et banni à la fois"
        );
        assert_eq!(
            unban(&core, t.space, t.b, t.c).await.status,
            StatusCode::NO_CONTENT
        );
        // Remet C dans l'état de départ : hors du serveur.
        let _ = kick(&core, t.space, t.b, t.c).await;
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn muting_a_non_member_is_not_found(pool: PgPool) {
    let core = Core::new(pool).await;
    let (t, _) = setup(&core).await;
    let r = mute(&core, t.space, t.b, t.t, json!(300)).await;
    assert_eq!(problem(&r), missing());
    let r = unmute(&core, t.space, t.b, t.t).await;
    assert_eq!(problem(&r), missing());
    assert_eq!(audit_count(&core, "member.muted").await, 0);
    assert_eq!(audit_count(&core, "member.unmuted").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_muted_member_keeps_removal_by_manage_messages(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/permissions", t.space, t.b),
            t.a,
            Some(json!({ "permissions": ["manage_messages"] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        mute(&core, t.space, t.a, t.b, json!(300)).await.status,
        StatusCode::OK
    );
    let r = core.say(t.c, t.conv, "à retirer").await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let id = r.body["id"].as_str().unwrap().to_owned();
    let r = core
        .call(
            "POST",
            &format!("/conversations/{}/messages/{id}/removal", t.conv),
            t.b,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.body);
}
