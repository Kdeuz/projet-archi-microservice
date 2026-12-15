//! Tests d'intégration de `core` : rôles et droits d'un serveur (E05-REQ-01, 02, 04 à 17,
//! 21 à 25, 66 ; INV-1, INV-2, INV-8).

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

fn invalid() -> (StatusCode, Option<&'static str>) {
    (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed"))
}

fn missing() -> (StatusCode, Option<&'static str>) {
    (StatusCode::NOT_FOUND, Some("not_found"))
}

fn id(v: &Value) -> Uuid {
    v.as_str().unwrap().parse().unwrap()
}

async fn make_role(core: &Core, user: Uuid, space: Uuid, name: &str, perms: Value) -> Reply {
    core.call(
        "POST",
        &format!("/servers/{space}/roles"),
        user,
        Some(json!({ "name": name, "permissions": perms })),
    )
    .await
}

async fn role(core: &Core, user: Uuid, space: Uuid, name: &str, perms: Value) -> Uuid {
    let r = make_role(core, user, space, name, perms).await;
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

async fn own(core: &Core, actor: Uuid, space: Uuid, target: Uuid, perms: Value) -> Reply {
    core.call(
        "PUT",
        &format!("/spaces/{space}/members/{target}/permissions"),
        actor,
        Some(json!({ "permissions": perms })),
    )
    .await
}

async fn defaults(core: &Core, actor: Uuid, space: Uuid, perms: Value) -> Reply {
    core.call(
        "PATCH",
        &format!("/servers/{space}/default-permissions"),
        actor,
        Some(json!({ "permissions": perms })),
    )
    .await
}

async fn order(core: &Core, actor: Uuid, space: Uuid, ids: &[Uuid]) -> Reply {
    core.call(
        "PUT",
        &format!("/servers/{space}/roles/order"),
        actor,
        Some(json!({ "role_ids": ids })),
    )
    .await
}

async fn space_of(core: &Core, user: Uuid, space: Uuid) -> Value {
    let r = core.get(&format!("/spaces/{space}"), user).await;
    assert_eq!(r.status, StatusCode::OK);
    r.body
}

async fn positions(core: &Core, space: Uuid) -> Vec<(String, i32)> {
    sqlx::query_as("SELECT name, position FROM roles WHERE space_id = $1 ORDER BY position")
        .bind(space)
        .fetch_all(&core.pool)
        .await
        .unwrap()
}

fn types(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .map(|f| f["type"].as_str().unwrap().to_owned())
        .collect()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn permissions_are_the_union_of_default_role_and_own(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let r = role(&core, k.a, k.space, "mute", json!(["mute_members"])).await;
    assert_eq!(
        give(&core, k.a, k.space, k.c, &[r]).await.status,
        StatusCode::OK
    );
    let r = own(&core, k.a, k.space, k.c, json!(["view_audit_log"])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["permissions"], json!(["view_audit_log"]));
    let space = space_of(&core, k.c, k.space).await;
    assert_eq!(
        space["my_permissions"],
        json!(["invite_members", "mute_members", "view_audit_log"])
    );
    assert_eq!(space["my_rank"], json!(2));
    assert_eq!(
        space["server"]["default_permissions"],
        json!(["invite_members"])
    );
    // B n'a ni rôle ni droit en propre : défaut seul, rang 0.
    let space = space_of(&core, k.b, k.space).await;
    assert_eq!(space["my_permissions"], json!(["invite_members"]));
    assert_eq!(space["my_rank"], json!(0));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn owner_holds_every_permission_at_the_top(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let space = space_of(&core, k.a, k.space).await;
    assert_eq!(space["my_permissions"].as_array().unwrap().len(), 8);
    assert_eq!(space["my_rank"], Value::Null);
    let list = core.get("/spaces", k.a).await;
    assert_eq!(list.body["spaces"][0]["my_rank"], Value::Null);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn role_names_are_validated_and_may_repeat(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    for name in ["", "   ", &"x".repeat(101), "a\u{7}b"] {
        let r = make_role(&core, k.a, k.space, name, json!([])).await;
        assert_eq!(problem(&r), invalid(), "{name:?}");
    }
    let r = make_role(&core, k.a, k.space, &"é".repeat(100), json!([])).await;
    assert_eq!(r.status, StatusCode::CREATED);
    for _ in 0..2 {
        let r = make_role(&core, k.a, k.space, " modo ", json!([])).await;
        assert_eq!(r.status, StatusCode::CREATED);
        assert_eq!(r.body["name"], json!("modo"));
    }
    assert_eq!(positions(&core, k.space).await.len(), 3);
}

#[sqlx::test(migrations = false)]
async fn migration_gives_existing_and_new_servers_the_invite_default(pool: PgPool) {
    for migration in MIGRATOR.iter() {
        if migration.version == 20 {
            sqlx::raw_sql(
                "INSERT INTO spaces (id, kind, name) \
                 VALUES ('00000000-0000-0000-0000-000000000001', 'server', 'old'); \
                 INSERT INTO servers (space_id, owner_id) \
                 VALUES ('00000000-0000-0000-0000-000000000001', gen_random_uuid());",
            )
            .execute(&pool)
            .await
            .unwrap();
        }
        sqlx::raw_sql(migration.sql.as_ref())
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO spaces (id, kind, name) \
         VALUES ('00000000-0000-0000-0000-000000000002', 'server', 'new'); \
         INSERT INTO servers (space_id, owner_id) \
         VALUES ('00000000-0000-0000-0000-000000000002', gen_random_uuid());",
    )
    .execute(&pool)
    .await
    .unwrap();
    let all: Vec<Vec<String>> =
        sqlx::query_scalar("SELECT default_permissions FROM servers ORDER BY space_id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(all, vec![vec!["invite_members".to_owned()]; 2]);
    // La base refuse un droit hors des huit.
    let bad = sqlx::query("UPDATE servers SET default_permissions = '{fly}'")
        .execute(&pool)
        .await;
    assert!(bad.is_err());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn creation_stacks_roles_from_position_one_and_delivers_the_list(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let mut frames = core.frames(&[k.a, k.b, k.c]).await;
    let modo = make_role(&core, k.a, k.space, "modo", json!(["kick_members"])).await;
    assert_eq!(modo.status, StatusCode::CREATED);
    assert_eq!(modo.body["position"], json!(1));
    assert_eq!(modo.body["space_id"], json!(k.space));
    let admin = make_role(&core, k.a, k.space, "admin", json!(["ban_members"])).await;
    assert_eq!(admin.body["position"], json!(1));
    assert_eq!(
        positions(&core, k.space).await,
        [("admin".to_owned(), 1), ("modo".to_owned(), 2)]
    );
    for u in [k.a, k.b, k.c] {
        let f = frames.next(u).await;
        assert_eq!(f["type"], json!("server.roles.updated"));
        assert_eq!(f["data"]["roles"].as_array().unwrap().len(), 1);
        let f = frames.next(u).await;
        assert_eq!(f["type"], json!("server.roles.updated"));
        assert_eq!(f["data"]["space_id"], json!(k.space));
        let roles = f["data"]["roles"].as_array().unwrap();
        assert_eq!(roles[0]["name"], json!("admin"));
        assert_eq!(roles[1]["name"], json!("modo"));
        assert_eq!(roles[1]["position"], json!(2));
    }
    let r = core.get(&format!("/servers/{}/roles", k.space), k.c).await;
    assert_eq!(r.status, StatusCode::OK);
    let names: Vec<&str> = r.body["roles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["admin", "modo"]);
    assert_eq!(r.body["roles"][0]["permissions"], json!(["ban_members"]));
    let gone = core.get(&format!("/servers/{}/roles", k.t), k.t).await;
    assert_eq!(problem(&gone), missing());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_fifty_first_role_is_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    sqlx::query(
        "INSERT INTO roles (id, space_id, name, position) \
         SELECT gen_random_uuid(), $1, 'r', n FROM generate_series(1, 50) n",
    )
    .bind(k.space)
    .execute(&core.pool)
    .await
    .unwrap();
    let r = make_role(&core, k.a, k.space, "one more", json!([])).await;
    assert_eq!(problem(&r), (StatusCode::CONFLICT, Some("roles_full")));
    assert_eq!(positions(&core, k.space).await.len(), 50);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unknown_permission_values_are_refused_everywhere(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let fly = json!(["fly"]);
    assert_eq!(
        problem(&make_role(&core, k.a, k.space, "x", fly.clone()).await),
        invalid()
    );
    let r = role(&core, k.a, k.space, "ok", json!([])).await;
    let patch = core
        .call(
            "PATCH",
            &format!("/servers/{}/roles/{r}", k.space),
            k.a,
            Some(json!({ "permissions": ["fly"] })),
        )
        .await;
    assert_eq!(problem(&patch), invalid());
    assert_eq!(
        problem(&defaults(&core, k.a, k.space, fly.clone()).await),
        invalid()
    );
    assert_eq!(
        problem(&own(&core, k.a, k.space, k.b, fly).await),
        invalid()
    );
    // Doublons ôtés, ordre canonique.
    let r = make_role(
        &core,
        k.a,
        k.space,
        "y",
        json!(["ban_members", "kick_members", "ban_members"]),
    )
    .await;
    assert_eq!(
        r.body["permissions"],
        json!(["kick_members", "ban_members"])
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_member_without_manage_roles_writes_nothing(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let r = make_role(&core, k.c, k.space, "x", json!([])).await;
    assert_eq!(problem(&r), denied());
    assert_eq!(core.count("SELECT count(*) FROM roles").await, 0);
    let r = role(&core, k.a, k.space, "modo", json!([])).await;
    let patch = core
        .call(
            "PATCH",
            &format!("/servers/{}/roles/{r}", k.space),
            k.c,
            Some(json!({ "name": "z" })),
        )
        .await;
    assert_eq!(problem(&patch), denied());
    let del = core
        .call(
            "DELETE",
            &format!("/servers/{}/roles/{r}", k.space),
            k.c,
            None,
        )
        .await;
    assert_eq!(problem(&del), denied());
    assert_eq!(
        problem(&give(&core, k.c, k.space, k.b, &[r]).await),
        denied()
    );
    assert_eq!(
        problem(&own(&core, k.c, k.space, k.b, json!([])).await),
        denied()
    );
    assert_eq!(
        core.count("SELECT count(*) FROM audit_log WHERE action LIKE 'role.%'")
            .await,
        1
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn assignment_changes_the_member_and_delivers_its_rights(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let modo = role(&core, k.a, k.space, "modo", json!(["kick_members"])).await;
    let mut frames = core.frames(&[k.a, k.b, k.c]).await;
    let r = give(&core, k.a, k.space, k.b, &[modo]).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["user_id"], json!(k.b));
    assert_eq!(r.body["role_ids"], json!([modo]));
    let got = frames.drain(k.b).await;
    assert_eq!(types(&got), ["member.updated", "space.updated"]);
    assert_eq!(got[0]["data"]["member"], r.body);
    let space = &got[1]["data"]["space"];
    assert_eq!(
        space["my_permissions"],
        json!(["invite_members", "kick_members"])
    );
    assert_eq!(space["my_rank"], json!(2));
    // Les autres reçoivent le membre, mais pas de `space.updated` : leurs droits sont inchangés.
    assert_eq!(types(&frames.drain(k.c).await), ["member.updated"]);
    assert_eq!(types(&frames.drain(k.a).await), ["member.updated"]);
    // Rejouer : rien n'est écrit, rien n'est livré.
    let before = core.count("SELECT count(*) FROM audit_log").await;
    let r = give(&core, k.a, k.space, k.b, &[modo]).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(core.count("SELECT count(*) FROM audit_log").await, before);
    frames.none(k.b).await;
    // Un rôle d'un autre serveur : `422`.
    let other = core
        .call("POST", "/servers", k.a, Some(json!({ "name": "Autre" })))
        .await;
    let other: Uuid = id(&other.body["space_id"]);
    let foreign = role(&core, k.a, other, "etranger", json!([])).await;
    assert_eq!(
        problem(&give(&core, k.a, k.space, k.b, &[foreign]).await),
        invalid()
    );
    let r = give(&core, k.a, k.space, k.b, &[]).await;
    assert_eq!(r.body["role_ids"], json!([]));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn order_rewrites_positions_and_refuses_a_stale_list(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let r1 = role(&core, k.a, k.space, "r1", json!([])).await;
    let r2 = role(&core, k.a, k.space, "r2", json!([])).await;
    let r3 = role(&core, k.a, k.space, "r3", json!(["kick_members"])).await;
    assert_eq!(positions(&core, k.space).await[0].0, "r3");
    let mut frames = core.frames(&[k.a, k.c]).await;
    let r = order(&core, k.a, k.space, &[r1, r2, r3]).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let names: Vec<&str> = r.body["roles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["r1", "r2", "r3"]);
    assert_eq!(r.body["roles"][2]["position"], json!(3));
    for u in [k.a, k.c] {
        assert_eq!(types(&frames.drain(u).await), ["server.roles.updated"]);
    }
    let stale = (StatusCode::CONFLICT, Some("roles_outdated"));
    for ids in [
        vec![r1, r2],
        vec![r1, r2, r3, Uuid::now_v7()],
        vec![r1, r1, r2],
    ] {
        let r = order(&core, k.a, k.space, &ids).await;
        assert_eq!(problem(&r), stale);
    }
    assert_eq!(
        positions(&core, k.space).await,
        [
            ("r1".to_owned(), 1),
            ("r2".to_owned(), 2),
            ("r3".to_owned(), 3)
        ]
    );
    // Le propriétaire seul réordonne, même avec `manage_roles`.
    let m = role(&core, k.a, k.space, "m", json!(["manage_roles"])).await;
    assert_eq!(
        give(&core, k.a, k.space, k.b, &[m]).await.status,
        StatusCode::OK
    );
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM roles ORDER BY position")
        .fetch_all(&core.pool)
        .await
        .unwrap();
    assert_eq!(problem(&order(&core, k.b, k.space, &ids).await), denied());
    assert_eq!(problem(&order(&core, k.c, k.space, &ids).await), denied());
    assert_eq!(problem(&order(&core, k.t, k.space, &ids).await), missing());
}

/// Rôles a (position 1, rang 2), b (position 2, rang 3, `manage_roles` et `kick_members`), c
/// (position 3, rang 4). B porte b : rang 3.
/// T, ami de A, est ajouté et porte b aussi.
async fn ladder(core: &Core, k: &Club) -> (Uuid, Uuid, Uuid) {
    let c = role(core, k.a, k.space, "c", json!(["kick_members"])).await;
    let b = role(
        core,
        k.a,
        k.space,
        "b",
        json!(["manage_roles", "kick_members"]),
    )
    .await;
    let a = role(core, k.a, k.space, "a", json!(["kick_members"])).await;
    core.make_friends(k.a, k.t, "tom").await;
    let r = core
        .call(
            "POST",
            &format!("/spaces/{}/members", k.space),
            k.a,
            Some(json!({ "user_id": k.t })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(
        give(core, k.a, k.space, k.b, &[b]).await.status,
        StatusCode::OK
    );
    assert_eq!(
        give(core, k.a, k.space, k.t, &[b]).await.status,
        StatusCode::OK
    );
    (a, b, c)
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn hierarchy_blocks_equal_or_higher_ranks_and_roles(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let (a, b, c) = ladder(&core, &k).await;
    assert_eq!(space_of(&core, k.b, k.space).await["my_rank"], json!(3));
    // Un rôle de rang 3 (égal au rang de B) ou 4 : refus.
    assert_eq!(
        problem(&give(&core, k.b, k.space, k.c, &[b]).await),
        denied()
    );
    assert_eq!(
        problem(&give(&core, k.b, k.space, k.c, &[c]).await),
        denied()
    );
    // Un membre de rang 3 : refus, pour les rôles comme pour les droits en propre.
    assert_eq!(
        problem(&give(&core, k.b, k.space, k.t, &[a]).await),
        denied()
    );
    assert_eq!(
        problem(&own(&core, k.b, k.space, k.t, json!([])).await),
        denied()
    );
    // Retirer un rôle de rang 3 d'un membre de rang inférieur est refusé aussi.
    assert_eq!(
        give(&core, k.a, k.space, k.c, &[b]).await.status,
        StatusCode::OK
    );
    assert_eq!(
        problem(&give(&core, k.b, k.space, k.c, &[]).await),
        denied()
    );
    assert_eq!(
        give(&core, k.a, k.space, k.c, &[]).await.status,
        StatusCode::OK
    );
    // Un rôle strictement inférieur à un membre de rang inférieur : accepté.
    let r = give(&core, k.b, k.space, k.c, &[a]).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    // Régler, supprimer un rôle de rang égal ou supérieur : refus.
    for role in [b, c] {
        let patch = core
            .call(
                "PATCH",
                &format!("/servers/{}/roles/{role}", k.space),
                k.b,
                Some(json!({ "name": "z" })),
            )
            .await;
        assert_eq!(problem(&patch), denied());
        let del = core
            .call(
                "DELETE",
                &format!("/servers/{}/roles/{role}", k.space),
                k.b,
                None,
            )
            .await;
        assert_eq!(problem(&del), denied());
    }
    let patch = core
        .call(
            "PATCH",
            &format!("/servers/{}/roles/{a}", k.space),
            k.b,
            Some(json!({ "name": "z" })),
        )
        .await;
    assert_eq!(patch.status, StatusCode::OK);
    assert_eq!(patch.body["name"], json!("z"));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_top_is_out_of_reach_and_self_targeting_comes_first(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let (a, b, _) = ladder(&core, &k).await;
    assert_eq!(
        problem(&give(&core, k.b, k.space, k.a, &[a]).await),
        denied()
    );
    assert_eq!(
        problem(&own(&core, k.b, k.space, k.a, json!([])).await),
        denied()
    );
    let self_target = (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"));
    assert_eq!(
        problem(&give(&core, k.b, k.space, k.b, &[a]).await),
        self_target
    );
    assert_eq!(
        problem(&give(&core, k.a, k.space, k.a, &[b]).await),
        self_target
    );
    assert_eq!(
        problem(&own(&core, k.b, k.space, k.b, json!([])).await),
        self_target
    );
    assert_eq!(
        problem(&own(&core, k.a, k.space, k.a, json!([])).await),
        self_target
    );
    // Même sans `manage_roles`, soi-même passe avant le droit.
    assert_eq!(
        problem(&give(&core, k.c, k.space, k.c, &[]).await),
        self_target
    );
    // Non-membre visé : `404`.
    let stranger = Uuid::now_v7();
    assert_eq!(
        problem(&give(&core, k.a, k.space, stranger, &[]).await),
        missing()
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn nobody_grants_a_permission_it_does_not_hold(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = role(&core, k.a, k.space, "m", json!(["manage_roles"])).await;
    assert_eq!(
        give(&core, k.a, k.space, k.b, &[m]).await.status,
        StatusCode::OK
    );
    let r = make_role(&core, k.b, k.space, "x", json!(["ban_members"])).await;
    assert_eq!(problem(&r), denied());
    assert_eq!(positions(&core, k.space).await.len(), 1);
    assert_eq!(
        problem(&own(&core, k.b, k.space, k.c, json!(["ban_members"])).await),
        denied()
    );
    let patch = core
        .call(
            "PATCH",
            &format!("/servers/{}/roles/{m}", k.space),
            k.a,
            Some(json!({ "permissions": ["manage_roles", "ban_members"] })),
        )
        .await;
    assert_eq!(patch.status, StatusCode::OK);
    // B tient maintenant `ban_members` : le même appel passe.
    let r = make_role(&core, k.b, k.space, "x", json!(["ban_members"])).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn default_permissions_gate_invites_and_friend_adds(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    core.make_friends(k.c, k.t, "tom").await;
    let mut frames = core.frames(&[k.a, k.b, k.c]).await;
    // Seul le propriétaire règle les défauts.
    assert_eq!(
        problem(&defaults(&core, k.b, k.space, json!([])).await),
        denied()
    );
    assert_eq!(
        problem(&defaults(&core, k.t, k.space, json!([])).await),
        missing()
    );
    let r = defaults(&core, k.a, k.space, json!([])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["server"]["default_permissions"], json!([]));
    assert_eq!(r.body["my_rank"], Value::Null);
    for u in [k.a, k.b, k.c] {
        let got = frames.drain(u).await;
        assert_eq!(types(&got), ["space.updated"]);
        assert_eq!(
            got[0]["data"]["space"]["server"]["default_permissions"],
            json!([])
        );
    }
    let invite = core
        .call(
            "POST",
            &format!("/servers/{}/invites", k.space),
            k.c,
            Some(json!({})),
        )
        .await;
    assert_eq!(problem(&invite), denied());
    let add = core
        .call(
            "POST",
            &format!("/spaces/{}/members", k.space),
            k.c,
            Some(json!({ "user_id": k.t })),
        )
        .await;
    assert_eq!(problem(&add), denied());
    assert_eq!(core.count("SELECT count(*) FROM invites").await, 0);
    // Défauts inchangés : aucune écriture.
    let rows = core.count("SELECT count(*) FROM audit_log").await;
    assert_eq!(
        defaults(&core, k.a, k.space, json!([])).await.status,
        StatusCode::OK
    );
    assert_eq!(core.count("SELECT count(*) FROM audit_log").await, rows);
    frames.none(k.b).await;
    // Rétablis : C invite à nouveau.
    defaults(&core, k.a, k.space, json!(["invite_members"])).await;
    let invite = core
        .call(
            "POST",
            &format!("/servers/{}/invites", k.space),
            k.c,
            Some(json!({})),
        )
        .await;
    assert_eq!(invite.status, StatusCode::CREATED);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn own_permissions_open_an_action_and_give_rank_one(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    defaults(&core, k.a, k.space, json!([])).await;
    let mut frames = core.frames(&[k.a, k.b, k.c]).await;
    let invite = core
        .call(
            "POST",
            &format!("/servers/{}/invites", k.space),
            k.c,
            Some(json!({})),
        )
        .await;
    assert_eq!(problem(&invite), denied());
    let r = own(&core, k.a, k.space, k.c, json!(["invite_members"])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["permissions"], json!(["invite_members"]));
    let got = frames.drain(k.c).await;
    assert_eq!(types(&got), ["member.updated", "space.updated"]);
    assert_eq!(got[1]["data"]["space"]["my_rank"], json!(1));
    assert_eq!(types(&frames.drain(k.b).await), ["member.updated"]);
    let invite = core
        .call(
            "POST",
            &format!("/servers/{}/invites", k.space),
            k.c,
            Some(json!({})),
        )
        .await;
    assert_eq!(invite.status, StatusCode::CREATED);
    assert_eq!(space_of(&core, k.c, k.space).await["my_rank"], json!(1));
    // Le membre étendu porte ses droits en propre, aussi dans la liste.
    let list = core.get(&format!("/spaces/{}/members", k.space), k.a).await;
    let c = list.body["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["user_id"] == json!(k.c))
        .unwrap();
    assert_eq!(c["permissions"], json!(["invite_members"]));
    assert_eq!(c["role_ids"], json!([]));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleting_a_role_strips_it_and_closes_the_gap(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let first = role(&core, k.a, k.space, "first", json!(["kick_members"])).await;
    let modo = role(&core, k.a, k.space, "modo", json!(["mute_members"])).await;
    let last = role(&core, k.a, k.space, "last", json!([])).await;
    assert_eq!(
        give(&core, k.a, k.space, k.b, &[first, modo]).await.status,
        StatusCode::OK
    );
    assert_eq!(space_of(&core, k.b, k.space).await["my_rank"], json!(4));
    let mut frames = core.frames(&[k.a, k.b]).await;
    let del = core
        .call(
            "DELETE",
            &format!("/servers/{}/roles/{modo}", k.space),
            k.a,
            None,
        )
        .await;
    assert_eq!(del.status, StatusCode::NO_CONTENT);
    assert_eq!(
        positions(&core, k.space).await,
        [("last".to_owned(), 1), ("first".to_owned(), 2)]
    );
    let list = core.get("/spaces", k.b).await;
    assert_eq!(list.body["spaces"][0]["my_rank"], json!(3));
    let got = frames.drain(k.b).await;
    assert_eq!(types(&got), ["server.roles.updated", "space.updated"]);
    assert_eq!(
        got[1]["data"]["space"]["my_permissions"],
        json!(["invite_members", "kick_members"])
    );
    assert_eq!(types(&frames.drain(k.a).await), ["server.roles.updated"]);
    let members = core.get(&format!("/spaces/{}/members", k.a), k.a).await;
    assert_eq!(members.status, StatusCode::NOT_FOUND);
    let members = core.get(&format!("/spaces/{}/members", k.space), k.a).await;
    let b = members.body["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["user_id"] == json!(k.b))
        .unwrap();
    assert_eq!(b["role_ids"], json!([first]));
    let again = core
        .call(
            "DELETE",
            &format!("/servers/{}/roles/{modo}", k.space),
            k.a,
            None,
        )
        .await;
    assert_eq!(problem(&again), missing());
    let _ = last;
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

async fn patch_role(core: &Core, actor: Uuid, space: Uuid, role: Uuid) -> Reply {
    core.call(
        "PATCH",
        &format!("/servers/{space}/roles/{role}"),
        actor,
        Some(json!({ "name": "z" })),
    )
    .await
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_role_holder_ranks_two_and_own_permissions_rank_one(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let r = role(&core, k.a, k.space, "only", json!(["kick_members"])).await;
    assert_eq!(
        give(&core, k.a, k.space, k.b, &[r]).await.status,
        StatusCode::OK
    );
    let o = own(&core, k.a, k.space, k.c, json!(["kick_members"])).await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    assert_eq!(space_of(&core, k.b, k.space).await["my_rank"], json!(2));
    assert_eq!(space_of(&core, k.c, k.space).await["my_rank"], json!(1));
    assert_eq!(space_of(&core, k.a, k.space).await["my_rank"], Value::Null);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn creating_a_role_changes_no_comparison_between_members(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let r = role(&core, k.a, k.space, "low", json!(["kick_members"])).await;
    assert_eq!(
        give(&core, k.a, k.space, k.b, &[r]).await.status,
        StatusCode::OK
    );
    let o = own(&core, k.a, k.space, k.c, json!(["kick_members"])).await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    // Avant : C n'exclut pas B, B exclut C.
    assert_eq!(problem(&kick(&core, k.space, k.c, k.b).await), denied());
    assert_eq!(
        kick(&core, k.space, k.b, k.c).await.status,
        StatusCode::NO_CONTENT
    );
    // A rajoute C et lui rend `kick_members`, puis crée un rôle.
    core.make_friends(k.a, k.c, "carol").await;
    let r = core
        .call(
            "POST",
            &format!("/spaces/{}/members", k.space),
            k.a,
            Some(json!({ "user_id": k.c })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let o = own(&core, k.a, k.space, k.c, json!(["kick_members"])).await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    role(&core, k.a, k.space, "newer", json!([])).await;
    // Après : mêmes résultats.
    assert_eq!(problem(&kick(&core, k.space, k.c, k.b).await), denied());
    assert_eq!(
        kick(&core, k.space, k.b, k.c).await.status,
        StatusCode::NO_CONTENT
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleting_a_lower_role_changes_no_comparison_between_members(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let held = role(&core, k.a, k.space, "held", json!(["kick_members"])).await;
    let under = role(&core, k.a, k.space, "under", json!([])).await;
    assert_eq!(
        give(&core, k.a, k.space, k.b, &[held]).await.status,
        StatusCode::OK
    );
    let o = own(&core, k.a, k.space, k.c, json!(["kick_members"])).await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    let del = core
        .call(
            "DELETE",
            &format!("/servers/{}/roles/{under}", k.space),
            k.a,
            None,
        )
        .await;
    assert_eq!(del.status, StatusCode::NO_CONTENT);
    assert_eq!(positions(&core, k.space).await, [("held".to_owned(), 1)]);
    assert_eq!(space_of(&core, k.b, k.space).await["my_rank"], json!(2));
    assert_eq!(problem(&kick(&core, k.space, k.c, k.b).await), denied());
    assert_eq!(
        kick(&core, k.space, k.b, k.c).await.status,
        StatusCode::NO_CONTENT
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_role_is_managed_only_below_the_actor_rank(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let mine = role(&core, k.a, k.space, "mine", json!(["manage_roles"])).await;
    let below = role(&core, k.a, k.space, "below", json!([])).await;
    assert_eq!(
        give(&core, k.a, k.space, k.b, &[mine]).await.status,
        StatusCode::OK
    );
    // B de rang 3 : rôle de rang 2 réglé, rôle de rang 3 refusé.
    assert_eq!(space_of(&core, k.b, k.space).await["my_rank"], json!(3));
    assert_eq!(
        patch_role(&core, k.b, k.space, below).await.status,
        StatusCode::OK
    );
    assert_eq!(
        problem(&patch_role(&core, k.b, k.space, mine).await),
        denied()
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_creation_delivers_the_shifted_rank_to_each_shifted_holder(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let r = role(&core, k.a, k.space, "only", json!([])).await;
    for u in [k.b, k.c] {
        assert_eq!(
            give(&core, k.a, k.space, u, &[r]).await.status,
            StatusCode::OK
        );
    }
    let mut frames = core.frames(&[k.b, k.c]).await;
    role(&core, k.a, k.space, "newer", json!([])).await;
    for u in [k.b, k.c] {
        let got = frames.drain(u).await;
        assert_eq!(types(&got), ["server.roles.updated", "space.updated"]);
        assert_eq!(got[1]["data"]["space"]["my_rank"], json!(3));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn every_action_writes_one_audit_row_without_names(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let modo = role(&core, k.a, k.space, "modo", json!(["kick_members"])).await;
    let other = role(&core, k.a, k.space, "autre", json!([])).await;
    let patch = core
        .call(
            "PATCH",
            &format!("/servers/{}/roles/{modo}", k.space),
            k.a,
            Some(json!({ "name": "secret-nom", "permissions": ["kick_members", "mute_members"] })),
        )
        .await;
    assert_eq!(patch.status, StatusCode::OK);
    give(&core, k.a, k.space, k.b, &[modo]).await;
    own(&core, k.a, k.space, k.c, json!(["view_audit_log"])).await;
    order(&core, k.a, k.space, &[modo, other]).await;
    defaults(
        &core,
        k.a,
        k.space,
        json!(["invite_members", "ban_members"]),
    )
    .await;
    core.call(
        "DELETE",
        &format!("/servers/{}/roles/{other}", k.space),
        k.a,
        None,
    )
    .await;
    // Refusé : aucune ligne.
    make_role(&core, k.c, k.space, "x", json!([])).await;
    let rows: Vec<(String, Option<Uuid>, Value)> = sqlx::query_as(
        "SELECT action, target_user_id, details FROM audit_log \
         WHERE action NOT IN ('message.removed', 'member.excluded') ORDER BY id",
    )
    .fetch_all(&core.pool)
    .await
    .unwrap();
    let actions: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(
        actions,
        [
            "role.created",
            "role.created",
            "role.updated",
            "member.roles_changed",
            "member.permissions_changed",
            "roles.reordered",
            "server.permissions_changed",
            "role.deleted",
        ]
    );
    assert_eq!(
        rows[0].2,
        json!({ "role_id": modo, "permissions": ["kick_members"] })
    );
    assert_eq!(
        rows[2].2,
        json!({ "role_id": modo, "permissions": ["mute_members", "kick_members"] })
    );
    assert_eq!(rows[3].1, Some(k.b));
    assert_eq!(rows[3].2, json!({ "added": [modo], "removed": [] }));
    assert_eq!(rows[4].1, Some(k.c));
    assert_eq!(rows[4].2, json!({ "permissions": ["view_audit_log"] }));
    assert_eq!(rows[5].2, json!({}));
    assert_eq!(
        rows[6].2,
        json!({ "permissions": ["invite_members", "ban_members"] })
    );
    assert_eq!(rows[7].2, json!({ "role_id": other }));
    let text: String = rows.iter().map(|r| r.2.to_string()).collect();
    for needle in [
        "secret-nom",
        "modo",
        "alice",
        "bob",
        &k.a.to_string(),
        &k.b.to_string(),
    ] {
        assert!(!text.contains(needle), "{needle} dans details");
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_non_member_gets_404_before_any_permission_check(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let role = role(&core, k.a, k.space, "modo", json!([])).await;
    let s = k.space;
    let t = k.t;
    let checks = [
        ("GET", format!("/servers/{s}/roles"), None),
        (
            "POST",
            format!("/servers/{s}/roles"),
            Some(json!({ "name": "x", "permissions": [] })),
        ),
        (
            "PATCH",
            format!("/servers/{s}/roles/{role}"),
            Some(json!({ "name": "x" })),
        ),
        ("DELETE", format!("/servers/{s}/roles/{role}"), None),
        (
            "PUT",
            format!("/servers/{s}/roles/order"),
            Some(json!({ "role_ids": [role] })),
        ),
        (
            "PATCH",
            format!("/servers/{s}/default-permissions"),
            Some(json!({ "permissions": [] })),
        ),
        (
            "PUT",
            format!("/spaces/{s}/members/{}/roles", k.b),
            Some(json!({ "role_ids": [] })),
        ),
        (
            "PUT",
            format!("/spaces/{s}/members/{t}/permissions"),
            Some(json!({ "permissions": [] })),
        ),
    ];
    for (method, path, body) in checks {
        let r = core.call(method, &path, t, body).await;
        assert_eq!(problem(&r), missing(), "{method} {path}");
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn groups_answer_404_to_role_and_permission_routes(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let s = g.space;
    for (method, path, body) in [
        ("GET", format!("/servers/{s}/roles"), None),
        (
            "POST",
            format!("/servers/{s}/roles"),
            Some(json!({ "name": "x", "permissions": [] })),
        ),
        (
            "PUT",
            format!("/spaces/{s}/members/{}/roles", g.b),
            Some(json!({ "role_ids": [] })),
        ),
    ] {
        let r = core.call(method, &path, g.a, body).await;
        assert_eq!(problem(&r), missing(), "{method} {path}");
    }
    let space = space_of(&core, g.b, g.space).await;
    assert_eq!(space["my_permissions"], json!([]));
    assert_eq!(space["my_rank"], json!(0));
    assert_eq!(space_of(&core, g.a, g.space).await["my_rank"], Value::Null);
    // Politique `all_members` : `invite_members` sans rang.
    let r = core
        .call(
            "PATCH",
            &format!("/groups/{s}"),
            g.a,
            Some(json!({ "add_policy": "all_members" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let space = space_of(&core, g.b, g.space).await;
    assert_eq!(space["my_permissions"], json!(["invite_members"]));
    assert_eq!(space["my_rank"], json!(0));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_orders_and_a_creation_leave_positions_one_to_n(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    for round in 0..50 {
        sqlx::query("DELETE FROM roles")
            .execute(&core.pool)
            .await
            .unwrap();
        let mut ids = vec![];
        for n in 0..3 {
            ids.push(role(&core, k.a, k.space, &format!("r{round}-{n}"), json!([])).await);
        }
        let reversed: Vec<Uuid> = ids.iter().rev().copied().collect();
        let rotated = vec![ids[1], ids[2], ids[0]];
        let (x, y, z) = tokio::join!(
            order(&core, k.a, k.space, &reversed),
            order(&core, k.a, k.space, &rotated),
            make_role(&core, k.a, k.space, "new", json!([])),
        );
        for r in [&x, &y] {
            assert!(
                r.status == StatusCode::OK
                    || problem(r) == (StatusCode::CONFLICT, Some("roles_outdated")),
                "{:?}",
                r.body
            );
        }
        assert_eq!(z.status, StatusCode::CREATED);
        let got: Vec<i32> = sqlx::query_scalar(
            "SELECT array_agg(position ORDER BY position) FROM roles WHERE space_id = $1",
        )
        .bind(k.space)
        .fetch_one(&core.pool)
        .await
        .unwrap();
        assert_eq!(
            got,
            (1..=got.len() as i32).collect::<Vec<_>>(),
            "tour {round}"
        );
        assert!(got.len() >= 3);
    }
}
