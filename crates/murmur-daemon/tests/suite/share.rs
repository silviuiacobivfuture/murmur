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

/// The dangerous things wait for ann, and happen only after a yes.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_guest_may_not_do_alone_waits_for_the_owner() {
    let (a, _b, c) = office().await;
    a.enable("sa", "one").await;
    a.ask(give(ShareLevel::Full, None)).await.unwrap();
    let remove = || {
        at(
            "alpha",
            GuestAsk::Act(GuestAct::Remove {
                agent: "one".parse().unwrap(),
            }),
        )
    };
    for _ in 0..2 {
        let answer = asked(&c, remove()).await;
        assert_eq!(answer, GuestAnswer::AsksOwner(Danger::RemoveAgent));
    }
    let status = a.status().await;
    assert_eq!(status.changes.len(), 1, "{:?}", status.changes);
    let Some(Change::ForGuest { name, wish, .. }) = &status.changes[0].change else {
        panic!("{:?}", status.changes);
    };
    assert_eq!((name.as_str(), *wish), ("bo", GuestWish::Remove));
    let change = &status.changes[0];
    let yes = super::changes::answer(change.id, true, super::changes::seen(change));
    a.ask(yes).await.unwrap();
    a.until("one is gone", |status| {
        status
            .machines
            .iter()
            .all(|one| one.name.as_str() != "alpha" || one.agents.is_empty())
    })
    .await;
}

/// An agent cannot ask in the name of a guest.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_guest_asks_for_a_guest() {
    let (a, _b, _c) = office().await;
    a.enable("sa", "one").await;
    a.ask(give(ShareLevel::Full, None)).await.unwrap();
    let change = Change::ForGuest {
        agent: "one@alpha".parse().unwrap(),
        who: None,
        name: "bo".into(),
        wish: GuestWish::Remove,
        claude: "sa".into(),
    };
    a.code(super::changes::ask(super::changes::one(), change))
        .await;
    assert!(a.status().await.changes.is_empty());
}

/// The guest's machine follows by itself, and nothing of it stays after the end.
#[tokio::test(flavor = "multi_thread")]
async fn a_guest_sees_the_agents_without_asking_until_it_ends() {
    let (a, _b, c) = office().await;
    a.enable("sa", "one").await;
    a.ask(give(ShareLevel::View, None)).await.unwrap();
    let views = async |is_open: bool| {
        for _ in 0..150 {
            let reply = c.ask(Request::Share(ShareAsk::Show)).await.unwrap();
            let Reply::Share(ShareReply::State { views, .. }) = reply else {
                panic!("{reply:?}");
            };
            let open = views.iter().any(|view| match &view.state {
                SharedState::Open(view) => view.agents.iter().any(|one| one.name.as_str() == "one"),
                SharedState::Away | SharedState::Ended => false,
            });
            if open == is_open {
                return views;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("it never changed to {is_open}");
    };
    let shown = views(true).await;
    assert_eq!(shown[0].machine.as_str(), "alpha");
    let with = "bo".parse().unwrap();
    a.ask(Request::Share(ShareAsk::End { with })).await.unwrap();
    let after = views(false).await;
    assert!(
        after
            .iter()
            .all(|view| !matches!(view.state, SharedState::Open(_)))
    );
}

/// The agents and programs on the guest's machine do not read along.
#[tokio::test(flavor = "multi_thread")]
async fn what_others_show_has_no_texts_before_the_guest_logs_in() {
    let (a, _b, c) = office().await;
    a.enable("sa", "one").await;
    let sent = super::humans::send(Sender::User, "one@alpha", "the secret plan");
    a.ask(sent).await.unwrap();
    a.ask(give(ShareLevel::View, None)).await.unwrap();
    let show = Request::Share(ShareAsk::Show);
    let mut is_open = false;
    for _ in 0..150 {
        let said = format!("{:?}", c.ask_once(&[&show]).await.unwrap());
        if said.contains("secret plan") {
            is_open = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(is_open, "the guest is logged in and never saw it");
    let out = Request::Login(LoginAsk::Out { everywhere: true });
    c.ask_once(&[&out]).await.unwrap();
    let said = format!("{:?}", c.ask_once(&[&show]).await.unwrap());
    assert!(
        said.contains("alpha") && !said.contains("secret plan"),
        "{said}"
    );
}
