//! What a stolen machine with a changed murmur leaves behind, once the Human
//! has removed it: nothing that still works.

use std::time::Duration;

use murmur_proto::*;
use tokio::time::timeout;

use crate::common::{
    claude::{NEW, human, led},
    liar::Liar,
    raw::Raw,
    *,
};

fn asking(key: &str) -> Request {
    Request::OpenDialog {
        claude_session: NEW.into(),
        key: key.into(),
        ask: Ask::Permission(Permission {
            tool: "Bash".into(),
            detail: "command: ls".into(),
            is_cut: false,
        }),
    }
}

fn remove(name: &str) -> Request {
    Request::RemoveMachine {
        machine: name.parse().unwrap(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_allows_nothing_that_is_asked_later() {
    let (mut a, b, _claude) = led().await;
    a.stop().await;
    let mut liar = Liar::instead_of(&a, &b).await;
    let author = Raw::id_of(&b);
    for sequence in 1..=300 {
        let dialog = EntryId { author, sequence };
        let reply = DialogReply::Allow(true);
        liar.claim_passing(Event::DialogAnswer { dialog, reply })
            .await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    // Neither while it is still there, nor when it is not.
    for key in ["before", "after"] {
        let mut hook = b.client().await;
        let waiting = tokio::spawn(async move { hook.request(&asking(key)).await.unwrap() });
        let status = b.until("it asks", |s| !s.dialogs.is_empty()).await;
        assert!(!waiting.is_finished());
        // The Human decides, as always.
        let allow = Request::AnswerDialog {
            dialog: status.dialogs[0].id,
            reply: DialogReply::Allow(key == "after"),
        };
        human(&b, allow).await.unwrap();
        let told = timeout(PATIENCE, waiting).await.unwrap().unwrap();
        let answer = Some(DialogReply::Allow(key == "after"));
        assert_eq!(told, Reply::DialogAnswered { answer });
        if key == "before" {
            human(&b, remove("alpha")).await.unwrap();
            b.until("alone", |s| s.machines.len() == 1).await;
        }
    }
}
