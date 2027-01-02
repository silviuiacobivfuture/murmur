//! Asking another person for an agent, between whole daemons. alpha and beta belong to ann,
//! gamma to bo.

use murmur_client::place::Place;
use murmur_proto::{
    EntryId, GuestAct, GuestAnswer, GuestAsk, PeopleAsk, PeopleReply, Reply, Request, ShareAsk,
    ShareLevel, ShareRefusal, ShareReply, Waiting, WishInfo, WishState,
};

use super::{
    humans::office,
    login::{at, code},
};
use crate::common::*;

fn ask_agent(why: &str) -> Request {
    Request::People(PeopleAsk::AskAgent {
        of: "ann".parse().unwrap(),
        why: why.into(),
        millis: None,
    })
}

fn lend(wish: EntryId, level: ShareLevel) -> Request {
    Request::People(PeopleAsk::Lend {
        wish,
        agent: "one@alpha".parse().unwrap(),
        level,
        millis: None,
        trusted: vec![],
    })
}

fn guest(guest: GuestAsk) -> Request {
    Request::Share(ShareAsk::Guest {
        machine: "alpha".parse().unwrap(),
        guest,
    })
}

fn write(agent: &str) -> Request {
    guest(GuestAsk::Act(GuestAct::Write {
        agent: agent.parse().unwrap(),
        text: "hello".into(),
    }))
}

async fn answer(machine: &Machine, request: Request) -> GuestAnswer {
    match machine.ask(request).await.unwrap() {
        Reply::Share(ShareReply::Answer(answer)) => answer,
        other => panic!("{other:?}"),
    }
}

async fn wishes(machine: &Machine) -> Vec<WishInfo> {
    let asked = Request::People(PeopleAsk::Wishes);
    match machine.ask(asked).await.unwrap() {
        Reply::People(PeopleReply::Wishes(all)) => all,
        other => panic!("{other:?}"),
    }
}

/// Waits until the newest wish is in this state there.
async fn until(machine: &Machine, state: WishState) -> WishInfo {
    let found = async {
        loop {
            let all = wishes(machine).await;
            if let Some(wish) = all.into_iter().next().filter(|wish| wish.state == state) {
                return wish;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    let limit = std::time::Duration::from_secs(20);
    tokio::time::timeout(limit, found).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_asks_gets_one_agent_and_loses_it_at_the_end() {
    let (a, _b, c) = office().await;
    a.enable("sa", "one").await;
    a.enable("sx", "other").await;
    c.ask(ask_agent("to check my plan")).await.unwrap();
    let wish = until(&a, WishState::Waits).await;
    assert_eq!(wish.why, "to check my plan");
    let none = GuestAnswer::Refused(ShareRefusal::NoAccess);
    assert_eq!(answer(&c, write("one")).await, none);

    a.ask(lend(wish.id, ShareLevel::Full)).await.unwrap();
    let got = until(&c, WishState::Lent).await;
    assert_eq!(got.agent, Some("one@alpha".parse().unwrap()));
    assert_eq!(answer(&c, write("one")).await, GuestAnswer::Done);
    assert_eq!(answer(&c, write("other")).await, none);
    let view = answer(&c, guest(GuestAsk::Look { before: None })).await;
    let GuestAnswer::View(view) = view else {
        panic!("no view");
    };
    assert_eq!(view.agents.len(), 1);
    assert_eq!(view.history.len(), 1, "{:?}", view.history);

    let end = Request::People(PeopleAsk::End { wish: wish.id });
    a.ask(end).await.unwrap();
    assert_eq!(answer(&c, write("one")).await, none);
    until(&c, WishState::Ended).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_comes_with_its_reason() {
    let (a, _b, c) = office().await;
    c.ask(ask_agent("for a test")).await.unwrap();
    let wish = until(&a, WishState::Waits).await;
    let why = "all are busy".to_owned();
    let refuse = Request::People(PeopleAsk::Refuse { wish: wish.id, why });
    a.ask(refuse).await.unwrap();
    assert_eq!(until(&c, WishState::Refused).await.answer, "all are busy");
}

/// It neither asks, nor answers, nor reads what a person asks for.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_can_do_none_of_it() {
    let (a, _b, c) = office().await;
    a.enable("sa", "one").await;
    c.ask(ask_agent("a private reason")).await.unwrap();
    let wish = until(&a, WishState::Waits).await.id;
    let why = String::new();
    let human = a.place.lock().unwrap().clone();
    for request in [
        ask_agent("me too"),
        lend(wish, ShareLevel::Full),
        Request::People(PeopleAsk::Refuse { wish, why }),
        Request::People(PeopleAsk::End { wish }),
        Request::People(PeopleAsk::Wishes),
    ] {
        let mut agent = at(&a, Place::Agent).await;
        assert_eq!(code(&mut agent, &request).await, "login.agent");
    }
    let mut agent = at(&a, Place::Agent).await;
    let Ok(Reply::Inbox { items, .. }) = agent.request(&Request::Inbox).await else {
        panic!("no inbox");
    };
    let is_wish = |what: &Waiting| matches!(what, Waiting::Wish { .. });
    assert!(!items.iter().any(|item| is_wish(&item.what)));
    *a.place.lock().unwrap() = human;
    assert_eq!(wishes(&a).await[0].state, WishState::Waits);
}
