//! Tests d'intégration de `core` : réactions (E06-REQ-02 à 15, INV-1, INV-2, INV-4, INV-7).

mod support;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

const THUMB: &str = "👍";

fn enc(s: &str) -> String {
    s.bytes().map(|b| format!("%{b:02X}")).collect()
}

fn base(conv: Uuid, id: &Value) -> String {
    format!("/conversations/{conv}/messages/{}", id.as_str().unwrap())
}

fn react_path(conv: Uuid, id: &Value, emoji: &str) -> String {
    format!("{}/reactions/{}", base(conv, id), enc(emoji))
}

async fn put(core: &Core, user: Uuid, conv: Uuid, id: &Value, emoji: &str) -> Reply {
    core.call("PUT", &react_path(conv, id, emoji), user, None)
        .await
}

async fn del(core: &Core, user: Uuid, conv: Uuid, id: &Value, emoji: &str) -> Reply {
    core.call("DELETE", &react_path(conv, id, emoji), user, None)
        .await
}

async fn conv_seq(core: &Core, conv: Uuid) -> i64 {
    sqlx::query_scalar("SELECT seq FROM conversations WHERE id = $1")
        .bind(conv)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_reaction_reaches_each_recipient_with_its_own_me(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.a, k.conv, "salut").await.body["id"].clone();
    let mut frames = core.frames(&[k.a, k.b]).await;
    let r = put(&core, k.a, k.conv, &m, THUMB).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        r.body["reactions"],
        json!([{ "emoji": THUMB, "count": 1, "me": true }])
    );
    assert!(r.body["pinned_at"].is_null());
    let fa = frames.next(k.a).await;
    let fb = frames.next(k.b).await;
    assert_eq!(fa["type"], json!("message.updated"));
    assert_eq!(fa["data"]["seq"], json!(2));
    assert_eq!(fa["data"]["message"]["reactions"][0]["me"], json!(true));
    assert_eq!(fb["data"]["message"]["reactions"][0]["me"], json!(false));
    assert_eq!(fb["data"]["message"]["reactions"][0]["count"], json!(1));
    // Jamais d'identité de réacteur.
    assert!(!fb.to_string().contains("users"));
    // Un message jamais réagi porte `reactions: []`.
    let h = core
        .get(&format!("/conversations/{}/messages", k.conv), k.b)
        .await;
    assert_eq!(h.body["messages"][0]["reactions"][0]["me"], json!(false));
    let list = core.get("/conversations", k.a).await;
    assert!(list.status.is_success());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn concurrent_reactions_count_both_with_distinct_seq(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.a, k.conv, "salut").await.body["id"].clone();
    let (ra, rb) = tokio::join!(
        put(&core, k.a, k.conv, &m, THUMB),
        put(&core, k.b, k.conv, &m, THUMB)
    );
    assert_eq!(ra.status, StatusCode::OK);
    assert_eq!(rb.status, StatusCode::OK);
    let h = core
        .get(&format!("/conversations/{}/messages", k.conv), k.a)
        .await;
    assert_eq!(h.body["messages"][0]["reactions"][0]["count"], json!(2));
    assert_eq!(conv_seq(&core, k.conv).await, 3);
    let seqs: Vec<i64> = sqlx::query_scalar("SELECT last_change_seq FROM messages")
        .fetch_all(&core.pool)
        .await
        .unwrap();
    assert_eq!(seqs, vec![3]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn invalid_emoji_are_refused_and_forms_are_stable(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.a, k.conv, "salut").await.body["id"].clone();
    let long = "a".repeat(4096);
    for bad in ["a", "👍👍", "texte", "", long.as_str()] {
        let r = put(&core, k.a, k.conv, &m, bad).await;
        let expected = if bad.is_empty() {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::UNPROCESSABLE_ENTITY
        };
        assert_eq!(r.status, expected, "{bad:?} {:?}", r.body);
        if !bad.is_empty() {
            assert_eq!(r.body["code"], json!("validation_failed"));
        }
    }
    let r = del(&core, k.a, k.conv, &m, "a").await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(conv_seq(&core, k.conv).await, 1);
    // Formes : le résultat est fixé et identique à chaque appel.
    for emoji in ["❤", "❤\u{FE0F}", "👩\u{200D}💻"] {
        let first = put(&core, k.a, k.conv, &m, emoji).await;
        assert_eq!(first.status, StatusCode::OK, "{emoji:?}");
        let again = put(&core, k.a, k.conv, &m, emoji).await;
        assert_eq!(again.status, StatusCode::OK);
        assert_eq!(first.body, again.body);
    }
    // `❤` et `❤️` tombent sur la même ligne.
    let stored: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT emoji FROM message_reactions ORDER BY emoji")
            .fetch_all(&core.pool)
            .await
            .unwrap();
    assert_eq!(
        stored,
        vec!["❤\u{FE0F}".to_string(), "👩\u{200D}💻".to_string()]
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn the_twenty_first_distinct_emoji_is_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.a, k.conv, "salut").await.body["id"].clone();
    let emoji: Vec<&str> = emojis::Group::SmileysAndEmotion
        .emojis()
        .filter(|e| e.skin_tone().is_none() && e.as_str().chars().count() == 1)
        .map(|e| e.as_str())
        .take(21)
        .collect();
    assert_eq!(emoji.len(), 21);
    for e in &emoji[..20] {
        assert_eq!(put(&core, k.a, k.conv, &m, e).await.status, StatusCode::OK);
    }
    let seq = conv_seq(&core, k.conv).await;
    let r = put(&core, k.a, k.conv, &m, emoji[20]).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.body["code"], json!("reactions_full"));
    assert_eq!(conv_seq(&core, k.conv).await, seq);
    // Un emoji déjà présent passe, même message plein.
    let r = put(&core, k.b, k.conv, &m, emoji[0]).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(conv_seq(&core, k.conv).await, seq + 1);
    // La liste garde l'ordre de la première réaction de chaque emoji.
    let got: Vec<&str> = r.body["reactions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["emoji"].as_str().unwrap())
        .collect();
    assert_eq!(got, emoji[..20].to_vec());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn repeating_or_removing_an_absent_reaction_changes_nothing(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.a, k.conv, "salut").await.body["id"].clone();
    assert_eq!(
        del(&core, k.a, k.conv, &m, THUMB).await.status,
        StatusCode::OK
    );
    assert_eq!(conv_seq(&core, k.conv).await, 1);
    put(&core, k.a, k.conv, &m, THUMB).await;
    let mut frames = core.frames(&[k.a, k.b]).await;
    let r = put(&core, k.a, k.conv, &m, THUMB).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["reactions"][0]["count"], json!(1));
    assert_eq!(conv_seq(&core, k.conv).await, 2);
    frames.none(k.a).await;
    frames.none(k.b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn removing_only_drops_the_callers_own_reaction(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.a, k.conv, "salut").await.body["id"].clone();
    put(&core, k.a, k.conv, &m, THUMB).await;
    put(&core, k.b, k.conv, &m, THUMB).await;
    let r = del(&core, k.b, k.conv, &m, THUMB).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        r.body["reactions"],
        json!([{ "emoji": THUMB, "count": 1, "me": false }])
    );
    assert_eq!(conv_seq(&core, k.conv).await, 4);
    let r = del(&core, k.a, k.conv, &m, THUMB).await;
    assert_eq!(r.body["reactions"], json!([]));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_muted_member_is_refused_before_the_form_check(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.a, k.conv, "salut").await.body["id"].clone();
    let r = core
        .call(
            "PUT",
            &format!("/spaces/{}/members/{}/mute", k.space, k.c),
            k.a,
            Some(json!({ "duration_seconds": 300 })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    for r in [
        put(&core, k.c, k.conv, &m, "a").await,
        put(&core, k.c, k.conv, &m, THUMB).await,
        del(&core, k.c, k.conv, &m, THUMB).await,
    ] {
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{:?}", r.body);
        assert_eq!(r.body["code"], json!("member_muted"));
        assert!(r.body["muted_until"].is_string());
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_member_who_cannot_read_a_private_channel_gets_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.a, k.conv, "salut").await.body["id"].clone();
    let r = core
        .call(
            "PUT",
            &format!("/servers/{}/channels/{}/access", k.space, k.conv),
            k.a,
            Some(json!({ "private": true, "role_ids": [] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    for user in [k.c, k.t] {
        for r in [
            put(&core, user, k.conv, &m, THUMB).await,
            del(&core, user, k.conv, &m, THUMB).await,
        ] {
            assert_eq!(r.status, StatusCode::NOT_FOUND);
            assert_eq!(r.body["code"], json!("not_found"));
        }
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_dm_needs_an_accepted_friendship(pool: PgPool) {
    let core = Core::new(pool).await;
    let (conv, a, b) = core.open_dm("alice", "bob").await;
    let m = core.say(a, conv, "salut").await.body["id"].clone();
    assert_eq!(put(&core, b, conv, &m, THUMB).await.status, StatusCode::OK);
    let r = core.call("DELETE", &format!("/friends/{b}"), a, None).await;
    assert!(r.status.is_success(), "{:?}", r.body);
    for r in [
        put(&core, a, conv, &m, THUMB).await,
        del(&core, b, conv, &m, THUMB).await,
    ] {
        assert_eq!(r.status, StatusCode::FORBIDDEN);
        assert_eq!(r.body["code"], json!("dm_refused"));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn an_erased_message_refuses_reactions(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let gone = core.say(k.b, k.conv, "a").await.body["id"].clone();
    let removed = core.say(k.b, k.conv, "b").await.body["id"].clone();
    assert_eq!(
        core.call("DELETE", &base(k.conv, &gone), k.b, None)
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        core.call(
            "POST",
            &format!("{}/removal", base(k.conv, &removed)),
            k.a,
            None
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    for (id, code) in [(&gone, "message_deleted"), (&removed, "message_removed")] {
        for r in [
            put(&core, k.a, k.conv, id, THUMB).await,
            del(&core, k.a, k.conv, id, THUMB).await,
        ] {
            assert_eq!(r.status, StatusCode::CONFLICT);
            assert_eq!(r.body["code"], json!(code));
        }
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn changes_returns_a_message_whose_reaction_was_missed(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let m = core.say(k.a, k.conv, "salut").await.body["id"].clone();
    put(&core, k.b, k.conv, &m, THUMB).await;
    let r = core
        .get(
            &format!("/conversations/{}/changes?after_seq=1", k.conv),
            k.b,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["messages"][0]["reactions"][0]["me"], json!(true));
    let r = core
        .get(
            &format!("/conversations/{}/changes?after_seq=1", k.conv),
            k.a,
        )
        .await;
    assert_eq!(r.body["messages"][0]["reactions"][0]["me"], json!(false));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn delete_and_removal_erase_reactions_and_pin(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    for removal in [false, true] {
        let m = core.say(k.b, k.conv, "salut").await.body["id"].clone();
        put(&core, k.a, k.conv, &m, THUMB).await;
        put(&core, k.b, k.conv, &m, THUMB).await;
        let r = core
            .call("PUT", &format!("{}/pin", base(k.conv, &m)), k.a, None)
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
        let mut frames = core.frames(&[k.a]).await;
        let r = if removal {
            core.call("POST", &format!("{}/removal", base(k.conv, &m)), k.a, None)
                .await
        } else {
            core.call("DELETE", &base(k.conv, &m), k.b, None).await
        };
        assert_eq!(r.status, StatusCode::NO_CONTENT);
        let f = frames.next(k.a).await;
        assert_eq!(f["data"]["message"]["reactions"], json!([]));
        assert!(f["data"]["message"]["pinned_at"].is_null());
        assert_eq!(
            core.count("SELECT count(*) FROM message_reactions").await,
            0
        );
        assert_eq!(
            core.count(
                "SELECT count(*) FROM messages WHERE pinned_at IS NOT NULL OR pinned_by IS NOT NULL"
            )
            .await,
            0
        );
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn reactions_racing_a_removal_leave_nothing_behind(pool: PgPool) {
    let core = Core::new(pool).await;
    let k = club(&core).await;
    let mut readers = vec![k.a, k.b, k.c];
    for i in 0..17 {
        let u = core.user(&format!("extra{i}")).await;
        core.make_friends(k.a, u, &format!("extra{i}")).await;
        let r = core
            .call(
                "POST",
                &format!("/spaces/{}/members", k.space),
                k.a,
                Some(json!({ "user_id": u })),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
        readers.push(u);
    }
    let emoji: Vec<&str> = emojis::Group::SmileysAndEmotion
        .emojis()
        .filter(|e| e.skin_tone().is_none() && e.as_str().chars().count() == 1)
        .map(|e| e.as_str())
        .take(3)
        .collect();
    for _ in 0..50 {
        let m = core.say(k.b, k.conv, "course").await.body["id"].clone();
        let mut calls = vec![];
        for (i, u) in readers.iter().enumerate() {
            calls.push(Box::pin(put(&core, *u, k.conv, &m, emoji[i % 3])));
        }
        let removal_path = format!("{}/removal", base(k.conv, &m));
        let removal = core.call("POST", &removal_path, k.a, None);
        let (results, removed) = tokio::join!(futures_util::future::join_all(calls), removal);
        assert_eq!(removed.status, StatusCode::NO_CONTENT);
        for r in results {
            assert!(
                r.status == StatusCode::OK || r.status == StatusCode::CONFLICT,
                "{:?}",
                r.body
            );
        }
        assert_eq!(
            core.count("SELECT count(*) FROM message_reactions").await,
            0
        );
    }
    let dup = core
        .count(
            "SELECT count(*) FROM (SELECT last_change_seq FROM messages \
             GROUP BY last_change_seq HAVING count(*) > 1) d",
        )
        .await;
    assert_eq!(dup, 0);
}
