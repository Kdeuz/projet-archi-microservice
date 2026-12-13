//! « No responders » : sans `identity`, la fermeture `1013` arrive avant le délai de 500 ms.
//! Binaire à part : dans `ws.rs`, un répondeur est toujours abonné.

mod support;

use std::time::{Duration, Instant};

use support::*;
use uuid::Uuid;

#[tokio::test]
async fn no_identity_closes_1013_before_500ms_without_presence() {
    let h = Harness::without_identity(300).await;
    let (user, sid) = (Uuid::now_v7(), Uuid::now_v7());
    let mut changes = h.watch(user).await;
    let started = Instant::now();
    let mut ws = h.connect(user, sid).await;
    assert_eq!(close_code(&mut ws).await, 1013);
    assert!(started.elapsed() < Duration::from_millis(500));
    changes.expect_none().await;
}
