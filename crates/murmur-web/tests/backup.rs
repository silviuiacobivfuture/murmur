//! Backups and a lost machine, asked for by the page.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{
    nets::PASSWORD,
    own::{self, backups},
    setup,
};
use murmur_proto::{BackupAsk, Request};
use serde_json::{Value, json};

#[tokio::test]
async fn the_page_makes_shows_and_brings_back_a_backup_and_keeps_no_password() {
    let setup = setup(0).await;
    own::calm(&mut setup.daemon.world.lock().unwrap().status);
    let cookie = setup.pair().await;
    let secret = backups::SECRET;
    for (body, kind) in [
        (json!({"ask": "show"}), "state"),
        (
            json!({"ask": "make", "secret": secret, "files": true, "password": PASSWORD}),
            "made",
        ),
        (
            json!({"ask": "look", "file": backups::OLD, "secret": secret}),
            "preview",
        ),
        (
            json!({"ask": "restore", "file": backups::OLD, "secret": secret, "machine": "desk",
                "how": {"alone": {"lost": ["laptop"]}}, "password": PASSWORD}),
            "restored",
        ),
        (json!({"ask": "look_lost", "machine": "laptop"}), "lost"),
        (
            json!({"ask": "lost", "machine": "laptop", "password": PASSWORD}),
            "removed",
        ),
    ] {
        let sent = body.to_string();
        let answer = setup.post("/api/asks/backup", &cookie, &sent).await;
        assert_eq!(answer.status, 200, "{body}: {}", answer.text());
        let reply: Value = serde_json::from_slice(&answer.body).unwrap();
        assert_eq!(reply["backup"], kind, "{reply}");
        assert!(!answer.text().contains(PASSWORD) && !answer.text().contains(secret));
    }
    let asked = setup.daemon.asked();
    let is_backup = |request: &&Request| matches!(request, Request::Backup(_));
    assert_eq!(asked.iter().filter(is_backup).count(), 6);
    assert!(matches!(
        asked.last(),
        Some(Request::Backup(BackupAsk::Lost { .. }))
    ));
}

/// It is not paired, so it gets nothing, not even the list.
#[tokio::test]
async fn nobody_else_asks_about_backups() {
    let setup = setup(0).await;
    let body = json!({"ask": "show"}).to_string();
    let answer = setup.post("/api/asks/backup", "", &body).await;
    assert!(answer.status >= 400, "{}", answer.text());
    assert_eq!(setup.daemon.asked(), []);
}
