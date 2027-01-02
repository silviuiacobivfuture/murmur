//! What a stolen machine with a changed murmur leaves behind, once the Human
//! has removed it: nothing that still works.

use std::time::Duration;

use murmur_core::{Label, MachineId};
use murmur_proto::*;
use tokio::time::timeout;

use crate::common::{
    claude::{NEW, human, led},
    liar::Liar,
    pages::*,
    phone::*,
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

/// "This machine is lost": out of all rooms, and out of the group where the devices are.
fn lost(name: &str) -> Request {
    Request::Login(LoginAsk::Remove {
        machine: name.parse().unwrap(),
        password: Secret(PASSWORD.into()),
    })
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

/// In the group of the own machines, where the devices are known.
fn own_id(machine: &Machine) -> MachineId {
    let text = std::fs::read_dir(machine.folder.path().join("data/own")).unwrap();
    let places = text.map(|place| place.unwrap().path());
    let place = places
        .filter(|place| place.join("session.json").exists())
        .max()
        .unwrap();
    let seed = std::fs::read(place.join("machine.key")).unwrap();
    let seed: [u8; 32] = seed.try_into().unwrap();
    murmur_net::MachineKey::from_seed(&seed).unwrap().id()
}

/// It makes a pass for a phone of the thief, which comes to the page of `there`.
async fn let_in(liar: &mut Liar, there: &Machine, page: &str) -> Browser {
    let machine = own_id(there);
    let phone = PhoneId([9; 16]);
    let name = Some("tablet".parse().unwrap());
    let code = "ab".repeat(32);
    let hash = *blake3::hash(code.as_bytes()).as_bytes();
    let pass = Event::PhonePass {
        phone,
        machine,
        hash,
        pairs: false,
    };
    liar.claim(Event::Phone { phone, name }).await;
    liar.claim(pass).await;
    let pass = pass_to(page, &code);
    until_known(&pass).await;
    Browser::enter(&pass).await.unwrap()
}

async fn until_out(phone: &Browser) {
    let out = async {
        while phone.status().await != 401 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, out).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn it_leaves_no_phone_behind() {
    let [mut a, mut b] = with_page().await;
    let page = page_of(&a).await;
    let honest = Browser::pair(&a, "pixel").await;
    b.until("the phone", |s| s.phones.len() == 1).await;
    b.stop().await;
    (a.as_own, b.as_own) = (true, true);
    let mut liar = Liar::instead_of(&b, &a).await;
    let thief = let_in(&mut liar, &a, &page).await;
    assert_eq!(thief.status().await, 200);
    // The Human sees through whom it came.
    let devices = a.status().await.devices;
    let through: Vec<_> = devices
        .iter()
        .map(|one| (one.name.as_str(), one.through.as_ref().map(Label::as_str)))
        .collect();
    assert_eq!(through, [("pixel", None), ("tablet", Some("beta"))]);
    a.ask(lost("beta")).await.unwrap();
    until_out(&thief).await;
    assert_eq!(honest.status().await, 200);
    a.stop().await;
    a.resume().await;
    let page = page_of(&a).await;
    assert_eq!(thief.at(&page).status().await, 401);
    assert_eq!(honest.at(&page).status().await, 200);
}

/// The phone gets passes for all other pages from the first one it is in.
#[tokio::test(flavor = "multi_thread")]
async fn nor_one_that_went_on_to_another_page() {
    let [mut a, mut b, c] = with_page().await;
    let page = page_of(&a).await;
    let honest = Browser::pair(&a, "pixel").await;
    c.until("the phone", |s| s.phones.len() == 1).await;
    let good = honest.until_pass_for("gamma").await;
    b.stop().await;
    (a.as_own, b.as_own) = (true, true);
    let mut liar = Liar::instead_of(&b, &a).await;
    let thief = let_in(&mut liar, &a, &page).await;
    let pass = thief.until_pass_for("gamma").await;
    let known = |s: &Status| s.phones.len() == 2;
    c.until("both phones", known).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    a.stop().await;
    page_of(&c).await;
    let honest = Browser::enter(&good).await.unwrap();
    let thief = Browser::enter(&pass).await.unwrap();
    assert_eq!(thief.status().await, 200);
    // Perhaps only `alpha` knows that the phone came through `beta`. It then ends
    // that as soon as it is back.
    c.ask(lost("beta")).await.unwrap();
    a.resume().await;
    until_out(&thief).await;
    assert_eq!(honest.status().await, 200);
    for machine in [&a, &c] {
        let gone = |s: &Status| s.devices.iter().all(|one| one.name.as_str() == "pixel");
        machine.until("only the own one", gone).await;
    }
}
