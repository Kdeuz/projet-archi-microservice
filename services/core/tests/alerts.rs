//! Tests d'intégration de `core` : signalement et alertes (E05-REQ-51 à 67 ; INV-1, INV-2, INV-7,
//! INV-8).

mod support;

use axum::http::StatusCode;
use core_service::{MIGRATOR, alerts};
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

fn denied() -> (StatusCode, Option<&'static str>) {
    (StatusCode::FORBIDDEN, Some("permission_denied"))
}

fn missing() -> (StatusCode, Option<&'static str>) {
    (StatusCode::NOT_FOUND, Some("not_found"))
}

fn types(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .map(|f| f["type"].as_str().unwrap().to_owned())
        .collect()
}

fn msg(conv: Uuid, m: Uuid) -> String {
    format!("/conversations/{conv}/messages/{m}")
}

async fn report(core: &Core, user: Uuid, conv: Uuid, m: Uuid) -> Reply {
    core.call("POST", &format!("{}/reports", msg(conv, m)), user, None)
        .await
}

async fn decide(core: &Core, user: Uuid, space: Uuid, alert: Uuid, what: &str) -> Reply {
    core.call(
        "POST",
        &format!("/spaces/{space}/alerts/{alert}/{what}"),
        user,
        None,
    )
    .await
}

async fn say(core: &Core, user: Uuid, conv: Uuid, text: &str) -> Uuid {
    let r = core.say(user, conv, text).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    id(&r.body["id"])
}

async fn role(core: &Core, owner: Uuid, space: Uuid, name: &str, perms: Value) -> Uuid {
    let r = core
        .call(
            "POST",
            &format!("/servers/{space}/roles"),
            owner,
            Some(json!({ "name": name, "permissions": perms })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    id(&r.body["role_id"])
}

async fn give(core: &Core, owner: Uuid, space: Uuid, user: Uuid, roles: &[Uuid]) {
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{space}/members/{user}/roles"),
            owner,
            Some(json!({ "role_ids": roles })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}

struct Setup {
    k: Club,
    d: Uuid,
    e: Uuid,
    /// Salon privé « staff », réservé au rôle « vip » que porte D.
    staff: Uuid,
}

/// « Club » : A propriétaire, B « mod » (`manage_messages`), C, D, E membres. D porte « vip » ;
/// « staff » est privé et réservé à « vip ». Les trames de mise en place ne sont pas écoutées.
async fn setup(core: &Core) -> Setup {
    let k = club(core).await;
    let mut extra = vec![];
    for name in ["dave", "erin"] {
        let u = core.user(name).await;
        core.make_friends(k.a, u, name).await;
        let r = core
            .call(
                "POST",
                &format!("/spaces/{}/members", k.space),
                k.a,
                Some(json!({ "user_id": u })),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
        extra.push(u);
    }
    let (d, e) = (extra[0], extra[1]);
    let modo = role(core, k.a, k.space, "mod", json!(["manage_messages"])).await;
    let vip = role(core, k.a, k.space, "vip", json!([])).await;
    give(core, k.a, k.space, k.b, &[modo]).await;
    give(core, k.a, k.space, d, &[vip]).await;
    let r = core
        .call(
            "POST",
            &format!("/servers/{}/channels", k.space),
            k.a,
            Some(json!({ "name": "staff", "category_id": null })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let staff = id(&r.body["conversation_id"]);
    let r = core
        .call(
            "PUT",
            &format!("/servers/{}/channels/{staff}/access", k.space),
            k.a,
            Some(json!({ "private": true, "role_ids": [vip] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    Setup { k, d, e, staff }
}

async fn alert_of(core: &Core, m: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM moderation_alerts WHERE message_id = $1 AND status = 'open'")
        .bind(m)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

async fn message_row(core: &Core, m: Uuid) -> (String, Option<String>, i64) {
    sqlx::query_as("SELECT state, content, last_change_seq FROM messages WHERE id = $1")
        .bind(m)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_report_opens_an_alert_and_changes_nothing_else(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    let m = say(&core, s.d, k.conv, "bad").await;
    let before = message_row(&core, m).await;
    let audit_before = core.count("SELECT count(*) FROM audit_log").await;
    let seq_before = core
        .count("SELECT sum(seq)::bigint FROM conversations")
        .await;
    let mut frames = core.frames(&[k.a, k.b, k.c, s.d, s.e]).await;
    let r = report(&core, k.c, k.conv, m).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let a = alert_of(&core, m).await;
    assert_eq!(r.body, json!({ "alert_id": a }));
    let row: (String, String, String) =
        sqlx::query_as("SELECT source, reason, status FROM moderation_alerts WHERE id = $1")
            .bind(a)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!(row, ("report".into(), "report".into(), "open".into()));
    assert_eq!(core.count("SELECT count(*) FROM alert_reports").await, 1);
    assert_eq!(message_row(&core, m).await, before);
    assert_eq!(
        core.count("SELECT sum(seq)::bigint FROM conversations")
            .await,
        seq_before
    );
    assert_eq!(
        core.count("SELECT count(*) FROM audit_log").await,
        audit_before
    );
    // E05-REQ-63 : alert.updated à A et B seulement, sans identifiant de reporter.
    for u in [k.a, k.b] {
        let f = frames.next(u).await;
        assert_eq!(f["type"], json!("alert.updated"));
        assert_eq!(f["data"]["alert"]["alert_id"], json!(a));
        assert_eq!(f["data"]["alert"]["report_count"], json!(1));
        assert!(!f.to_string().contains(&k.c.to_string()));
        frames.none(u).await;
    }
    for u in [k.c, s.d, s.e] {
        frames.none(u).await;
    }
    // E05-REQ-57 : répété, aucune écriture ni trame.
    let r = report(&core, k.c, k.conv, m).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body, json!({ "alert_id": a }));
    assert_eq!(core.count("SELECT count(*) FROM alert_reports").await, 1);
    frames.none(k.a).await;
    frames.none(k.b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_reports_share_one_alert(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    for i in 0..50 {
        let m = say(&core, s.d, k.conv, &format!("m{i}")).await;
        let (r1, r2) = tokio::join!(report(&core, k.c, k.conv, m), report(&core, s.e, k.conv, m));
        assert_eq!(r1.status, StatusCode::CREATED, "{:?}", r1.body);
        assert_eq!(r2.status, StatusCode::CREATED, "{:?}", r2.body);
        assert_eq!(r1.body, r2.body);
    }
    assert_eq!(
        core.count("SELECT count(*) FROM moderation_alerts WHERE status = 'open'")
            .await,
        50
    );
    assert_eq!(core.count("SELECT count(*) FROM alert_reports").await, 100);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn reports_are_refused_without_writing(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    let m = say(&core, s.d, k.conv, "x").await;
    // Soi.
    let r = report(&core, s.d, k.conv, m).await;
    assert_eq!(
        problem(&r),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
    );
    // Supprimé, retiré.
    let gone = say(&core, s.d, k.conv, "gone").await;
    let r = core.call("DELETE", &msg(k.conv, gone), s.d, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = report(&core, k.c, k.conv, gone).await;
    assert_eq!(problem(&r), (StatusCode::CONFLICT, Some("message_deleted")));
    let rem = say(&core, s.d, k.conv, "rem").await;
    let r = core
        .call("POST", &format!("{}/removal", msg(k.conv, rem)), k.b, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = report(&core, k.c, k.conv, rem).await;
    assert_eq!(problem(&r), (StatusCode::CONFLICT, Some("message_removed")));
    // MP.
    let (dm, x, y) = core.open_dm("xavier", "yann").await;
    let dm_msg = say(&core, x, dm, "hi").await;
    let r = report(&core, y, dm, dm_msg).await;
    assert_eq!(problem(&r), missing());
    // Hors accès : non-membre, salon privé non lu, message d'un autre salon.
    assert_eq!(problem(&report(&core, k.t, k.conv, m).await), missing());
    let sm = say(&core, s.d, s.staff, "secret").await;
    assert_eq!(problem(&report(&core, k.c, s.staff, sm).await), missing());
    assert_eq!(problem(&report(&core, k.c, k.conv, sm).await), missing());
    assert_eq!(
        core.count("SELECT count(*) FROM moderation_alerts").await,
        0
    );
    assert_eq!(core.count("SELECT count(*) FROM alert_reports").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn alerts_are_read_by_moderators_who_read_the_channel(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    let m = say(&core, s.d, k.conv, "bad").await;
    assert_eq!(
        report(&core, k.c, k.conv, m).await.status,
        StatusCode::CREATED
    );
    assert_eq!(
        report(&core, s.e, k.conv, m).await.status,
        StatusCode::CREATED
    );
    let a = alert_of(&core, m).await;
    let list = format!("/spaces/{}/alerts", k.space);
    let one = format!("{list}/{a}");
    // Sans droit : 403 ; non-membre : 404.
    for p in [&list, &one] {
        assert_eq!(problem(&core.get(p, k.c).await), denied());
        assert_eq!(problem(&core.get(p, k.t).await), missing());
    }
    for what in ["confirm", "reject"] {
        let r = decide(&core, k.c, k.space, a, what).await;
        assert_eq!(problem(&r), denied());
        let r = decide(&core, k.t, k.space, a, what).await;
        assert_eq!(problem(&r), missing());
    }
    // Lecture : report_count, aucun reporter.
    let r = core.get(&one, k.b).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["report_count"], json!(2));
    assert_eq!(r.body["status"], json!("open"));
    assert_eq!(r.body["message"]["content"], json!("bad"));
    let text = r.body.to_string();
    assert!(!text.contains(&k.c.to_string()) && !text.contains(&s.e.to_string()));
    let r = core.get(&list, k.b).await;
    assert_eq!(r.body["alerts"].as_array().unwrap().len(), 1);
    // Salon privé : l'alerte n'existe pas pour B, qui ne lit pas « staff ».
    let sm = say(&core, s.d, s.staff, "secret").await;
    assert_eq!(
        report(&core, k.a, s.staff, sm).await.status,
        StatusCode::CREATED
    );
    let hidden = alert_of(&core, sm).await;
    let r = core.get(&list, k.b).await;
    assert_eq!(r.body["alerts"].as_array().unwrap().len(), 1);
    assert_eq!(
        problem(&core.get(&format!("{list}/{hidden}"), k.b).await),
        missing()
    );
    for what in ["confirm", "reject"] {
        assert_eq!(
            problem(&decide(&core, k.b, k.space, hidden, what).await),
            missing()
        );
    }
    assert_eq!(message_row(&core, sm).await.0, "sent");
    // Le propriétaire lit les deux, la plus récente d'abord.
    let r = core.get(&list, k.a).await;
    let ids: Vec<Uuid> = r.body["alerts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| id(&x["alert_id"]))
        .collect();
    assert_eq!(ids, vec![hidden, a]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn list_returns_fifty_alerts_by_default(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    for i in 0..51 {
        let m = say(&core, s.d, k.conv, &format!("m{i}")).await;
        assert_eq!(
            report(&core, k.c, k.conv, m).await.status,
            StatusCode::CREATED
        );
    }
    let r = core.get(&format!("/spaces/{}/alerts", k.space), k.b).await;
    assert_eq!(r.body["alerts"].as_array().unwrap().len(), 50);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn list_filters_pages_and_validates(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    let mut alerts = vec![];
    for i in 0..3 {
        let m = say(&core, s.d, k.conv, &format!("m{i}")).await;
        assert_eq!(
            report(&core, k.c, k.conv, m).await.status,
            StatusCode::CREATED
        );
        alerts.push(alert_of(&core, m).await);
    }
    assert_eq!(
        decide(&core, k.b, k.space, alerts[0], "reject")
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    let list = format!("/spaces/{}/alerts", k.space);
    let got = |r: &Reply| -> Vec<Uuid> {
        r.body["alerts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| id(&x["alert_id"]))
            .collect()
    };
    assert_eq!(got(&core.get(&list, k.b).await), vec![alerts[2], alerts[1]]);
    let r = core.get(&format!("{list}?status=rejected"), k.b).await;
    assert_eq!(got(&r), vec![alerts[0]]);
    assert_eq!(r.body["alerts"][0]["decided_by"], json!(k.b));
    let r = core.get(&format!("{list}?limit=1"), k.b).await;
    assert_eq!(got(&r), vec![alerts[2]]);
    let r = core
        .get(&format!("{list}?limit=1&before={}", alerts[2]), k.b)
        .await;
    assert_eq!(got(&r), vec![alerts[1]]);
    for q in [
        "status=pending",
        "limit=0",
        "limit=101",
        "limit=x",
        "before=zz",
    ] {
        let r = core.get(&format!("{list}?{q}"), k.b).await;
        assert_eq!(
            problem(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("validation_failed")),
            "{q}"
        );
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn confirming_removes_the_message_and_audits_both(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    let m = say(&core, s.d, k.conv, "bad").await;
    report(&core, k.c, k.conv, m).await;
    let a = alert_of(&core, m).await;
    let seq_before = message_row(&core, m).await.2;
    let mut frames = core.frames(&[k.a, k.b, k.c, s.d, s.e, k.t]).await;
    let r = decide(&core, k.b, k.space, a, "confirm").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.body);
    let (state, content, seq) = message_row(&core, m).await;
    assert_eq!((state.as_str(), content), ("removed", None));
    assert!(seq > seq_before);
    let rows: Vec<(String, Option<Uuid>, Value)> =
        sqlx::query_as("SELECT action, target_message_id, details FROM audit_log WHERE action IN ('message.removed', 'alert.confirmed', 'alert.rejected') ORDER BY id")
            .fetch_all(&core.pool)
            .await
            .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, "message.removed");
    assert_eq!(rows[1].0, "alert.confirmed");
    let opened_at: String = sqlx::query_scalar(
        "SELECT to_char(opened_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"') \
         FROM moderation_alerts WHERE id = $1",
    )
    .bind(a)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!(
        rows[1].2,
        json!({ "alert_id": a, "source": "report", "reason": "report", "opened_at": opened_at })
    );
    let (status, by, at): (String, Option<Uuid>, bool) = sqlx::query_as(
        "SELECT status, decided_by, decided_at IS NOT NULL FROM moderation_alerts WHERE id = $1",
    )
    .bind(a)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!((status.as_str(), by, at), ("confirmed", Some(k.b), true));
    // Trames : message.updated aux membres du salon, alert.updated aux modérateurs.
    for u in [k.a, k.b] {
        let got = types(&frames.drain(u).await);
        assert!(got.contains(&"message.updated".to_owned()), "{u} {got:?}");
        assert!(got.contains(&"alert.updated".to_owned()), "{u} {got:?}");
    }
    for u in [k.c, s.d, s.e] {
        assert_eq!(types(&frames.drain(u).await), vec!["message.updated"]);
    }
    frames.none(k.t).await;
    // Fermée : 409 sans écriture.
    for what in ["confirm", "reject"] {
        let r = decide(&core, k.b, k.space, a, what).await;
        assert_eq!(problem(&r), (StatusCode::CONFLICT, Some("alert_closed")));
    }
    assert_eq!(core.count("SELECT count(*) FROM audit_log WHERE action IN ('message.removed', 'alert.confirmed', 'alert.rejected')").await, 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn confirming_a_deleted_message_only_closes_the_alert(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    let m = say(&core, s.d, k.conv, "bad").await;
    report(&core, k.c, k.conv, m).await;
    let a = alert_of(&core, m).await;
    let r = core.call("DELETE", &msg(k.conv, m), s.d, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let before = message_row(&core, m).await;
    let r = decide(&core, k.b, k.space, a, "confirm").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.body);
    assert_eq!(message_row(&core, m).await, before);
    assert_eq!(before.0, "deleted");
    let actions: Vec<String> = sqlx::query_scalar("SELECT action FROM audit_log WHERE action IN ('message.removed', 'alert.confirmed', 'alert.rejected')")
        .fetch_all(&core.pool)
        .await
        .unwrap();
    assert_eq!(actions, vec!["alert.confirmed"]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn rejecting_keeps_the_message(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    let m = say(&core, s.d, k.conv, "fine").await;
    report(&core, k.c, k.conv, m).await;
    let a = alert_of(&core, m).await;
    let before = message_row(&core, m).await;
    let mut frames = core.frames(&[k.a, k.b, k.c]).await;
    let r = decide(&core, k.b, k.space, a, "reject").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.body);
    assert_eq!(message_row(&core, m).await, before);
    let actions: Vec<String> = sqlx::query_scalar("SELECT action FROM audit_log WHERE action IN ('message.removed', 'alert.confirmed', 'alert.rejected')")
        .fetch_all(&core.pool)
        .await
        .unwrap();
    assert_eq!(actions, vec!["alert.rejected"]);
    assert_eq!(types(&frames.drain(k.b).await), vec!["alert.updated"]);
    frames.none(k.c).await;
    let (by, at): (Option<Uuid>, bool) = sqlx::query_as(
        "SELECT decided_by, decided_at IS NOT NULL FROM moderation_alerts WHERE id = $1",
    )
    .bind(a)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!((by, at), (Some(k.b), true));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_moderator_does_not_decide_the_alert_of_their_own_message(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    let m = say(&core, k.b, k.conv, "mine").await;
    report(&core, k.c, k.conv, m).await;
    let a = alert_of(&core, m).await;
    for what in ["confirm", "reject"] {
        let r = decide(&core, k.b, k.space, a, what).await;
        assert_eq!(
            problem(&r),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
        );
    }
    assert_eq!(core.count("SELECT count(*) FROM audit_log WHERE action IN ('message.removed', 'alert.confirmed', 'alert.rejected')").await, 0);
    assert_eq!(message_row(&core, m).await.0, "sent");
    // Un autre modérateur (le propriétaire) peut.
    assert_eq!(
        decide(&core, k.a, k.space, a, "confirm").await.status,
        StatusCode::NO_CONTENT
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_confirmations_close_the_alert_once(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    for i in 0..20 {
        let m = say(&core, s.d, k.conv, &format!("m{i}")).await;
        report(&core, k.c, k.conv, m).await;
        let a = alert_of(&core, m).await;
        let (r1, r2) = tokio::join!(
            decide(&core, k.a, k.space, a, "confirm"),
            decide(&core, k.b, k.space, a, "confirm")
        );
        let mut got = [problem(&r1), problem(&r2)];
        got.sort();
        assert_eq!(
            got,
            [
                (StatusCode::NO_CONTENT, None),
                (StatusCode::CONFLICT, Some("alert_closed"))
            ],
            "tour {i}"
        );
    }
    assert_eq!(
        core.count("SELECT count(*) FROM audit_log WHERE action = 'alert.confirmed'")
            .await,
        20
    );
    assert_eq!(
        core.count("SELECT count(*) FROM audit_log WHERE action = 'message.removed'")
            .await,
        20
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_report_racing_a_confirmation_never_stacks_open_alerts(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    for i in 0..50 {
        let m = say(&core, s.d, k.conv, &format!("m{i}")).await;
        report(&core, s.e, k.conv, m).await;
        let a = alert_of(&core, m).await;
        let (r1, r2) = tokio::join!(
            report(&core, k.c, k.conv, m),
            decide(&core, k.b, k.space, a, "confirm")
        );
        assert_eq!(r2.status, StatusCode::NO_CONTENT, "{:?}", r2.body);
        assert!(
            r1.status == StatusCode::CREATED
                || problem(&r1) == (StatusCode::CONFLICT, Some("message_removed")),
            "{:?}",
            r1.body
        );
        let open: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM moderation_alerts WHERE message_id = $1 AND status = 'open'",
        )
        .bind(m)
        .fetch_one(&core.pool)
        .await
        .unwrap();
        assert!(open <= 1);
        let late: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM alert_reports r JOIN moderation_alerts a ON a.id = r.alert_id \
             WHERE a.message_id = $1 AND a.status = 'confirmed' AND r.reporter_id = $2",
        )
        .bind(m)
        .bind(k.c)
        .fetch_one(&core.pool)
        .await
        .unwrap();
        // 201 : rattaché avant la décision. 409 : message déjà retiré, jamais rattaché.
        let expected = i64::from(r1.status == StatusCode::CREATED);
        assert_eq!(late, expected, "tour {i}: {:?}", r1.status);
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_group_has_alerts_too(pool: PgPool) {
    let core = Core::new(pool).await;
    let g = trio(&core).await;
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/permissions", g.space, g.b),
            g.a,
            Some(json!({ "permissions": ["manage_messages"] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let m = say(&core, g.a, g.conv, "bad").await;
    let mut frames = core.frames(&[g.a, g.b, g.c]).await;
    assert_eq!(
        report(&core, g.c, g.conv, m).await.status,
        StatusCode::CREATED
    );
    for u in [g.a, g.b] {
        assert_eq!(types(&frames.drain(u).await), vec!["alert.updated"]);
    }
    frames.none(g.c).await;
    let r = core.get(&format!("/spaces/{}/alerts", g.space), g.b).await;
    assert_eq!(r.body["alerts"].as_array().unwrap().len(), 1);
    assert_eq!(
        problem(&core.get(&format!("/spaces/{}/alerts", g.space), g.c).await),
        denied()
    );
    // L'administrateur est l'auteur : il ne décide pas sa propre alerte, B oui.
    let a = alert_of(&core, m).await;
    assert_eq!(
        problem(&decide(&core, g.a, g.space, a, "confirm").await),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
    );
    assert_eq!(
        decide(&core, g.b, g.space, a, "confirm").await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(message_row(&core, m).await.0, "removed");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn removal_by_right_in_a_channel(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    let m = say(&core, s.d, k.conv, "x").await;
    let path = format!("{}/removal", msg(k.conv, m));
    let mut frames = core.frames(&[k.a, k.b, k.c, s.d, s.e, k.t]).await;
    assert_eq!(
        problem(&core.call("POST", &path, k.c, None).await),
        denied()
    );
    assert_eq!(
        core.call("POST", &path, k.b, None).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(message_row(&core, m).await.0, "removed");
    for u in [k.a, k.b, k.c, s.d, s.e] {
        let f = frames.next(u).await;
        assert_eq!(f["type"], json!("message.updated"));
        assert_eq!(f["data"]["message"]["state"], json!("removed"));
    }
    frames.none(k.t).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_internal_interface_for_e09(pool: PgPool) {
    let core = Core::new(pool).await;
    let s = setup(&core).await;
    let k = &s.k;
    let m = say(&core, s.d, k.conv, "x").await;
    let mut tx = core.pool.begin().await.unwrap();
    // Sans alerte : aucune écriture.
    assert!(
        !alerts::attach_late_score(&mut tx, m, &["hate".into()], 0.9, "v1")
            .await
            .unwrap()
    );
    let new = |source, reason| alerts::NewAlert {
        space_id: k.space,
        conversation_id: k.conv,
        message_id: m,
        source,
        reason,
        classes: &[],
        max_score: None,
        model_version: None,
        reporter_id: None,
    };
    let first = alerts::open(&mut tx, &new("classifier", "no_verdict"))
        .await
        .unwrap();
    let second = alerts::open(&mut tx, &new("classifier", "no_verdict"))
        .await
        .unwrap();
    assert!(first.opened && !second.opened);
    assert_eq!(first.alert_id, second.alert_id);
    assert!(
        alerts::attach_late_score(&mut tx, m, &["hate".into()], 0.9, "v1")
            .await
            .unwrap()
    );
    tx.commit().await.unwrap();
    let (classes, score, version): (Vec<String>, Option<f32>, Option<String>) = sqlx::query_as(
        "SELECT classes, max_score, model_version FROM moderation_alerts WHERE id = $1",
    )
    .bind(first.alert_id)
    .fetch_one(&core.pool)
    .await
    .unwrap();
    assert_eq!(
        (classes, score, version),
        (vec!["hate".into()], Some(0.9), Some("v1".into()))
    );
    assert_eq!(
        core.count("SELECT count(*) FROM moderation_alerts").await,
        1
    );
    // Alerte de signalement : le score n'y entre pas.
    let m2 = say(&core, s.d, k.conv, "y").await;
    report(&core, k.c, k.conv, m2).await;
    let mut conn = core.pool.acquire().await.unwrap();
    assert!(
        !alerts::attach_late_score(&mut conn, m2, &["hate".into()], 0.9, "v1")
            .await
            .unwrap()
    );
    // Confirmer et rejeter écrivent dans la transaction de l'appelant ; l'abandon les annule.
    drop(conn);
    let mut tx = core.pool.begin().await.unwrap();
    alerts::confirm(&mut tx, first.alert_id, k.b).await.unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(message_row(&core, m).await.0, "sent");
    assert_eq!(core.count("SELECT count(*) FROM audit_log WHERE action IN ('message.removed', 'alert.confirmed', 'alert.rejected')").await, 0);
    let mut tx = core.pool.begin().await.unwrap();
    alerts::reject(&mut tx, first.alert_id, k.b).await.unwrap();
    let again = alerts::reject(&mut tx, first.alert_id, k.b).await;
    assert!(again.is_err());
}
