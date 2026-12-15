//! Tests d'intégration de `core` : parts d'export (story 2.4). Harnais dans `support`.

mod support;

use core_service::MIGRATOR;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

const PARTS: [&str; 6] = [
    "core.friendships",
    "core.blocks",
    "core.messages",
    "core.memberships",
    "core.invites",
    "core.reports",
];

async fn part(core: &Core, export_id: Uuid, part: &str) -> String {
    let bytes =
        common::export::read_part(&core.store, &common::export::object_name(export_id, part))
            .await
            .unwrap();
    String::from_utf8(bytes).unwrap()
}

async fn outbox_parts(core: &Core) -> Vec<(String, String)> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'core.export.part_ready' ORDER BY created_at, id",
    )
    .fetch_all(&core.pool)
    .await
    .unwrap();
    rows.iter()
        .map(|p| {
            (
                p["part"].as_str().unwrap().to_owned(),
                p["object_name"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn export_writes_six_parts_with_only_own_messages(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, a, b) = core.open_dm("alice", "bob").await;
    for i in 0..3 {
        core.say(b, conv, &format!("from-bob-{i}")).await;
    }
    for i in 0..2 {
        core.say(a, conv, &format!("from-alice-{i}")).await;
    }
    let c = core.user("carol").await;
    assert_eq!(
        core.call("PUT", &format!("/blocks/{c}"), b, None)
            .await
            .status,
        axum::http::StatusCode::NO_CONTENT
    );
    let export_id = Uuid::now_v7();
    let event = Core::event(
        "identity.export.requested",
        json!({ "export_id": export_id, "user_id": b }),
    );
    assert!(core.process(&event).await);

    let messages = part(&core, export_id, "core.messages").await;
    assert!(
        messages.starts_with("conversation_id,seq,state,content,created_at,edited_at,deleted_at\n")
    );
    assert_eq!(messages.lines().count(), 4, "{messages}");
    assert!(
        messages.contains("from-bob-0")
            && messages.contains("from-bob-2")
            && !messages.contains("from-alice")
    );
    let blocks = part(&core, export_id, "core.blocks").await;
    assert!(blocks.starts_with("user_id,created_at\n") && blocks.contains(&c.to_string()));
    let friendships = part(&core, export_id, "core.friendships").await;
    assert!(friendships.starts_with("user_id,status,created_at,updated_at\n"));
    assert_eq!(friendships.lines().count(), 2);
    assert!(friendships.contains(&a.to_string()) && friendships.contains("accepted"));

    let events = outbox_parts(&core).await;
    assert_eq!(events.len(), 6);
    for (p, name) in &events {
        assert!(PARTS.contains(&p.as_str()));
        assert_eq!(name, &common::export::object_name(export_id, p));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn replayed_export_rewrites_the_same_objects(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, _a, b) = core.open_dm("alice", "bob").await;
    let m = core.say(b, conv, "x").await;
    let export_id = Uuid::now_v7();
    let data = json!({ "export_id": export_id, "user_id": b });
    let first = Core::event("identity.export.requested", data.clone());
    assert!(core.process(&first).await);
    assert!(!core.process(&first).await);
    assert_eq!(outbox_parts(&core).await.len(), 6);
    let before = part(&core, export_id, "core.messages").await;
    // `identity` republie la demande à mi-délai : autre événement, mêmes noms.
    assert!(
        core.process(&Core::event("identity.export.requested", data))
            .await
    );
    assert_eq!(part(&core, export_id, "core.messages").await, before);
    let events = outbox_parts(&core).await;
    assert_eq!(events.len(), 12);
    let mut names: Vec<_> = events.iter().map(|(_, n)| n.clone()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 6);
    assert!(m.body["id"].is_string());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn memberships_part_lists_one_row_per_space_and_group_messages_are_exported(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = trio(&core).await;
    sqlx::query("UPDATE spaces SET name = 'Les amis' WHERE id = $1")
        .bind(t.space)
        .execute(&core.pool)
        .await
        .unwrap();
    // F : sans nom, B membre simple.
    let r = core
        .call("POST", "/groups", t.a, Some(json!({ "member_ids": [t.b] })))
        .await;
    let f: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
    core.call(
        "PUT",
        &format!("/spaces/{}/members/{}/nickname", t.space, t.b),
        t.b,
        Some(json!({ "nickname": "bob" })),
    )
    .await;
    sqlx::query("UPDATE members SET joined_at = '2026-01-01T00:00:00Z' WHERE space_id = $1")
        .bind(t.space)
        .execute(&core.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE members SET joined_at = '2026-02-01T00:00:00Z' WHERE space_id = $1")
        .bind(f)
        .execute(&core.pool)
        .await
        .unwrap();
    let r = core
        .call(
            "PUT",
            &format!("/groups/{}/admin", t.space),
            t.a,
            Some(json!({ "user_id": t.b })),
        )
        .await;
    assert!(r.status.is_success(), "{:?}", r.body);
    core.say(t.b, t.conv, "dans le groupe").await;
    let export_id = Uuid::now_v7();
    assert!(
        core.process(&Core::event(
            "identity.export.requested",
            json!({ "export_id": export_id, "user_id": t.b }),
        ))
        .await
    );
    let memberships = part(&core, export_id, "core.memberships").await;
    let expected = format!(
        "space_id,kind,name,nickname,is_admin,joined_at,is_owner,role_names,muted_until\n\
         {},group,Les amis,bob,true,2026-01-01T00:00:00Z,false,[],\n\
         {f},group,,,false,2026-02-01T00:00:00Z,false,[],\n",
        t.space
    );
    assert_eq!(memberships, expected);
    let messages = part(&core, export_id, "core.messages").await;
    assert!(messages.contains("dans le groupe") && messages.contains(&t.conv.to_string()));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn server_membership_names_the_owner_and_invites_part_lists_created_links(pool: PgPool) {
    let core = Core::new(pool).await;
    let t = club(&core).await;
    let r = core
        .call("POST", &format!("/servers/{}/invites", t.space), t.b, None)
        .await;
    let code = r.body["code"].as_str().unwrap().to_owned();
    for user in [t.a, t.b] {
        let export_id = Uuid::now_v7();
        assert!(
            core.process(&Core::event(
                "identity.export.requested",
                json!({ "export_id": export_id, "user_id": user }),
            ))
            .await
        );
        let memberships = part(&core, export_id, "core.memberships").await;
        let line = memberships
            .lines()
            .find(|l| l.contains(&t.space.to_string()))
            .unwrap();
        assert!(memberships.starts_with(
            "space_id,kind,name,nickname,is_admin,joined_at,is_owner,role_names,muted_until\n"
        ));
        assert!(line.contains(",server,Club,"), "{line}");
        assert!(
            line.contains(if user == t.a {
                ",true,[],"
            } else {
                ",false,[],"
            }),
            "{line}"
        );
        let invites = part(&core, export_id, "core.invites").await;
        assert!(invites.starts_with("code,space_id,created_at,expires_at,max_uses,uses\n"));
        if user == t.b {
            assert_eq!(invites.lines().count(), 2, "{invites}");
            assert!(invites.contains(&code) && invites.contains(&t.space.to_string()));
        } else {
            assert_eq!(invites.lines().count(), 1, "{invites}");
        }
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn export_carries_roles_mute_and_reports_without_text(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let id = |v: &serde_json::Value| -> Uuid { v.as_str().unwrap().parse().unwrap() };
    let mut roles = vec![];
    for name in ["haut, \"x\"", "bas"] {
        let r = core
            .call(
                "POST",
                &format!("/servers/{}/roles", k.space),
                k.a,
                Some(json!({ "name": name, "permissions": [] })),
            )
            .await;
        assert!(r.status.is_success(), "{:?}", r.body);
        roles.push(id(&r.body["role_id"]));
    }
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/roles", k.space, k.c),
            k.a,
            Some(json!({ "role_ids": roles })),
        )
        .await;
    assert!(r.status.is_success(), "{:?}", r.body);
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/mute", k.space, k.c),
            k.a,
            Some(json!({ "duration_seconds": 3600 })),
        )
        .await;
    assert!(r.status.is_success(), "{:?}", r.body);
    let m = core.say(k.b, k.conv, "texte secret").await;
    let m = id(&m.body["id"]);
    let r = core
        .call(
            "POST",
            &format!("/conversations/{}/messages/{m}/reports", k.conv),
            k.c,
            None,
        )
        .await;
    assert!(r.status.is_success(), "{:?}", r.body);
    let export_id = Uuid::now_v7();
    assert!(
        core.process(&Core::event(
            "identity.export.requested",
            json!({ "export_id": export_id, "user_id": k.c }),
        ))
        .await
    );
    let memberships = part(&core, export_id, "core.memberships").await;
    let line = memberships.lines().nth(1).unwrap();
    // Le premier rôle créé a la position la plus haute : il vient en tête.
    assert!(
        line.contains(r#","[""haut, \""x\"""", ""bas""]","#),
        "{line}"
    );
    assert!(!line.ends_with(','), "muted_until rempli : {line}");
    let reports = part(&core, export_id, "core.reports").await;
    assert!(reports.starts_with("message_id,conversation_id,created_at,alert_status\n"));
    assert_eq!(reports.lines().count(), 2, "{reports}");
    assert!(reports.contains(&m.to_string()) && reports.contains(",open"));
    assert!(!reports.contains("secret"));
    // Un autre compte n'a rien signalé.
    let other = Uuid::now_v7();
    assert!(
        core.process(&Core::event(
            "identity.export.requested",
            json!({ "export_id": other, "user_id": k.b }),
        ))
        .await
    );
    assert_eq!(part(&core, other, "core.reports").await.lines().count(), 1);
}
