//! Access of a guest to the agents of the owner, between whole daemons. gamma is the
//! machine of bo, who is a guest. alpha and beta belong to ann.

use murmur_proto::*;

use super::humans::office;
use crate::common::{thief::Thief, *};

fn give(level: ShareLevel, millis: Option<u64>) -> Request {
    Request::Share(ShareAsk::Give {
        with: "bo".parse().unwrap(),
        level,
        machines: vec!["alpha".parse().unwrap()],
        millis,
        trusted: vec![],
    })
}

fn at(machine: &str, ask: GuestAsk) -> Request {
    let machine = machine.parse().unwrap();
    Request::Share(ShareAsk::Guest {
        machine,
        guest: ask,
    })
}

fn look(machine: &str) -> Request {
    at(machine, GuestAsk::Look { before: None })
}

fn write(text: &str) -> GuestAct {
    GuestAct::Write {
        agent: "one".parse().unwrap(),
        text: text.into(),
    }
}

async fn asked(guest: &Machine, request: Request) -> GuestAnswer {
    match guest.ask(request).await.unwrap() {
        Reply::Share(ShareReply::Answer(answer)) => answer,
        other => panic!("{other:?}"),
    }
}

async fn end(owner: &Machine) {
    let with = "bo".parse().unwrap();
    owner
        .ask(Request::Share(ShareAsk::End { with }))
        .await
        .unwrap();
}

fn refused(refusal: ShareRefusal) -> GuestAnswer {
    GuestAnswer::Refused(refusal)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_guest_sees_and_writes_only_while_the_access_lasts() {
    let (a, _b, c) = office().await;
    a.enable("sa", "one").await;
    assert_eq!(
        asked(&c, look("alpha")).await,
        refused(ShareRefusal::NoAccess)
    );

    a.ask(give(ShareLevel::Full, None)).await.unwrap();
    let GuestAnswer::View(view) = asked(&c, look("alpha")).await else {
        panic!("no view");
    };
    assert_eq!(view.agents.len(), 1);
    assert_eq!(view.level, ShareLevel::Full);
    let done = asked(&c, at("alpha", GuestAsk::Act(write("hello")))).await;
    assert_eq!(done, GuestAnswer::Done);
    let GuestAnswer::View(view) = asked(&c, look("alpha")).await else {
        panic!("no view");
    };
    assert_eq!(view.history.len(), 1, "{:?}", view.history);
    // Not given for this one, which may not have heard of it yet.
    let other = asked(&c, look("beta")).await;
    let (none, elsewhere) = (ShareRefusal::NoAccess, ShareRefusal::OtherMachine);
    assert!(
        other == refused(none) || other == refused(elsewhere),
        "{other:?}"
    );

    end(&a).await;
    assert_eq!(
        asked(&c, look("alpha")).await,
        refused(ShareRefusal::NoAccess)
    );
    let late = asked(&c, at("alpha", GuestAsk::Act(write("late")))).await;
    assert_eq!(late, refused(ShareRefusal::NoAccess));
}

#[tokio::test(flavor = "multi_thread")]
async fn access_ends_by_itself() {
    let (a, _b, c) = office().await;
    a.ask(give(ShareLevel::View, Some(1))).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert_eq!(
        asked(&c, look("alpha")).await,
        refused(ShareRefusal::Expired)
    );
}

/// What a guest sees has no folder, no clipboard and nothing of other machines.
#[tokio::test(flavor = "multi_thread")]
async fn a_look_shows_nothing_else_of_the_owner() {
    let (a, b, c) = office().await;
    a.enable("sa", "one").await;
    b.enable("sb", "two").await;
    a.until("two is known", |status| {
        status
            .machines
            .iter()
            .any(|one| one.agents.iter().any(|agent| agent.name.as_str() == "two"))
    })
    .await;
    let text = "a secret of ann".to_owned();
    a.ask(Request::CopyText { text }).await.unwrap();
    a.ask(super::humans::send(
        Sender::User,
        "two@beta",
        "only for beta",
    ))
    .await
    .unwrap();
    a.ask(give(ShareLevel::View, None)).await.unwrap();
    let answer = asked(&c, look("alpha")).await;
    let all = serde_json::to_string(&answer).unwrap();
    assert!(matches!(answer, GuestAnswer::View(_)));
    for hidden in ["a secret of ann", "only for beta", "folder", "two"] {
        assert!(!all.contains(hidden), "{hidden}: {all}");
    }
}

/// With a changed murmur, which asks for things that the real one never would.
#[tokio::test(flavor = "multi_thread")]
async fn a_guest_with_full_access_still_gets_nothing_that_is_the_owners() {
    let (a, _b, mut c) = office().await;
    a.enable("sa", "one").await;
    a.ask(give(ShareLevel::Full, None)).await.unwrap();
    let guest = Thief::takes(&mut c, &a).await;
    for asked in [
        PeerAsked::Control(PeerControl::Look { room: None }),
        PeerAsked::Control(PeerControl::Permits),
        PeerAsked::Start(StartAsk::Look {
            machine: "alpha".parse().unwrap(),
        }),
        PeerAsked::Allow {
            area: Area::Ssh,
            pin: None,
            port: None,
            folders: None,
        },
        PeerAsked::Wake {
            agent: "one".parse().unwrap(),
        },
    ] {
        let answer = guest.ask(&asked, None).await;
        assert!(
            matches!(answer, PeerAnswer::Failed(_)),
            "{asked:?}: {answer:?}"
        );
    }
    let remove = GuestAct::Remove {
        agent: "one".parse().unwrap(),
    };
    let answer = guest
        .ask(&PeerAsked::Guest(GuestAsk::Act(remove)), None)
        .await;
    assert!(
        matches!(answer, PeerAnswer::Guest(GuestAnswer::AsksOwner(_))),
        "{answer:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn to_give_access_needs_the_password_and_to_end_it_does_not() {
    let (a, _b, _c) = office().await;
    let given = a.ask_once(&[&give(ShareLevel::Full, None)]).await;
    let Err(murmur_client::ClientError::Refused(failure)) = given else {
        panic!("{given:?}");
    };
    assert_eq!(failure.code, "login.password");
    a.ask(give(ShareLevel::Full, None)).await.unwrap();
    let with = "bo".parse().unwrap();
    let end = Request::Share(ShareAsk::End { with });
    a.ask_once(&[&end]).await.unwrap();
}
