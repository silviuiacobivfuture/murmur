//! People on one net who share no room: what they show each other, and how one gets into
//! a room of another, or an agent. ann has alpha and beta, bo has gamma.

use std::time::Duration;

use murmur_client::place::Place;
use murmur_proto::{
    AroundAsk, AroundReply, FirstPin, KnockInfo, NetAsked, NetPerson, NetState, PeopleAsk,
    PeopleReply, Reply, Request, Secret, Waiting, WishState,
};

use super::login::{at, code};
use crate::common::{near::Near, *};

fn around(ask: AroundAsk) -> Request {
    Request::People(PeopleAsk::Around(ask))
}

/// A machine of this account, in a room of its own.
async fn machine(near: &Near, account: &str, room: &str, name: &str) -> Machine {
    let machine = Machine::start_near(near, account).await;
    let create = Request::CreateRoom {
        room: room.parse().unwrap(),
        machine: name.parse().unwrap(),
        password: Some(Secret(PASSWORD.into())),
        another: false,
        pin: FirstPin::None,
    };
    machine.ask(create).await.unwrap();
    let named = Request::NameHuman {
        name: account.parse().unwrap(),
    };
    machine.ask(named).await.unwrap();
    machine
}

async fn two() -> (Machine, Machine) {
    let near = Near::default();
    let a = machine(&near, "ann", "shop", "alpha").await;
    let c = machine(&near, "bo", "lab", "gamma").await;
    (a, c)
}

async fn look(machine: &Machine) -> (Vec<NetPerson>, usize) {
    match machine.ask(around(AroundAsk::Look)).await.unwrap() {
        Reply::People(PeopleReply::Around(AroundReply::Found { people, silent })) => {
            (people, silent)
        }
        other => panic!("{other:?}"),
    }
}

async fn mine(machine: &Machine) -> (Vec<NetAsked>, Vec<KnockInfo>) {
    match machine.ask(around(AroundAsk::Mine)).await.unwrap() {
        Reply::People(PeopleReply::Around(AroundReply::Mine { asked, knocks, .. })) => {
            (asked, knocks)
        }
        other => panic!("{other:?}"),
    }
}

/// Waits until something is there. Each look also makes the machine ask again.
async fn until<T>(
    machine: &Machine,
    find: impl Fn(Vec<NetAsked>, Vec<KnockInfo>) -> Option<T>,
) -> T {
    let found = async {
        loop {
            let (asked, knocks) = mine(machine).await;
            if let Some(found) = find(asked, knocks) {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, found).await.unwrap()
}

async fn until_state(machine: &Machine, state: NetState) -> NetAsked {
    let is_it = |one: &NetAsked| one.state == state;
    until(machine, |asked, _| asked.into_iter().find(is_it)).await
}

async fn show(machine: &Machine) {
    let shown = around(AroundAsk::ShowRoom { shown: true });
    machine.ask(shown).await.unwrap();
}

async fn find_me(machine: &Machine, name: &str) {
    let name = Some(name.parse().unwrap());
    machine
        .ask(around(AroundAsk::FindMe { name }))
        .await
        .unwrap();
}

/// What gamma sends to get into the room that alpha shows.
async fn ask_join(c: &Machine, name: &str) -> Request {
    let (people, _) = look(c).await;
    around(AroundAsk::AskJoin {
        address: people[0].address,
        machine: people[0].machine,
        room: people[0].rooms[0].clone(),
        name: name.parse().unwrap(),
        why: "I do the tests".into(),
    })
}

fn no(knock: &KnockInfo, block: bool) -> Request {
    around(AroundAsk::No {
        knock: knock.id,
        why: "not now".into(),
        block,
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_shows_anything_until_they_turn_it_on() {
    let (a, c) = two().await;
    assert_eq!(look(&c).await, (vec![], 1));
    find_me(&a, "ann").await;
    let (people, silent) = look(&c).await;
    assert_eq!(silent, 0);
    assert_eq!(people[0].name, Some("ann".parse().unwrap()));
    assert_eq!(people[0].account.as_deref(), Some("ann"));
    assert!(people[0].rooms.is_empty());

    let none = around(AroundAsk::FindMe { name: None });
    a.ask(none).await.unwrap();
    show(&a).await;
    let (people, _) = look(&c).await;
    assert_eq!(people[0].name, None);
    assert_eq!(people[0].rooms[0].name, "shop".parse().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_lets_one_person_in_without_a_code_to_type() {
    let (a, c) = two().await;
    show(&a).await;
    c.ask(ask_join(&c, "bo").await).await.unwrap();
    let (_, knocks) = mine(&a).await;
    assert_eq!(knocks[0].why, "I do the tests");
    assert_eq!(knocks[0].source, "bo");
    a.ask(around(AroundAsk::Yes {
        knock: knocks[0].id,
    }))
    .await
    .unwrap();
    let ready = until_state(&c, NetState::Ready).await;
    let enter = around(AroundAsk::Enter {
        id: ready.id,
        machine: "gamma".parse().unwrap(),
    });
    c.ask(enter).await.unwrap();
    let status = a.until("bo is in", |status| status.humans.len() == 2).await;
    let names: Vec<_> = status.humans.iter().map(|one| one.name.clone()).collect();
    assert!(names.contains(&Some("bo".parse().unwrap())), "{names:?}");
    // The request is over on both sides.
    assert!(mine(&c).await.0.is_empty());
    assert!(mine(&a).await.1.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_arrives_with_its_reason_and_blocking_ends_further_ones() {
    let (a, c) = two().await;
    show(&a).await;
    c.ask(ask_join(&c, "bo").await).await.unwrap();
    let (_, knocks) = mine(&a).await;
    a.ask(no(&knocks[0], true)).await.unwrap();
    let refused = until_state(&c, NetState::Refused).await;
    assert_eq!(refused.answer, "not now");
    // Under another name it is still the same person.
    let request = ask_join(&c, "dan").await;
    let mut client = c.client().await;
    assert_eq!(code(&mut client, &request).await, "around.busy");
    assert!(mine(&a).await.1.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_gets_in_under_a_name_of_the_room_or_into_a_hidden_one() {
    let (a, c) = two().await;
    show(&a).await;
    let as_ann = ask_join(&c, "ann").await;
    let as_bo = ask_join(&c, "bo").await;
    let mut client = c.client().await;
    assert_eq!(code(&mut client, &as_ann).await, "around.name_taken");
    let hide = around(AroundAsk::ShowRoom { shown: false });
    a.ask(hide).await.unwrap();
    assert_eq!(code(&mut client, &as_bo).await, "around.gone");
    assert!(mine(&a).await.1.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_yes_there_is_nothing_to_enter() {
    let (a, c) = two().await;
    show(&a).await;
    c.ask(ask_join(&c, "bo").await).await.unwrap();
    let (asked, _) = mine(&c).await;
    let enter = around(AroundAsk::Enter {
        id: asked[0].id.clone(),
        machine: "gamma".parse().unwrap(),
    });
    let mut client = c.client().await;
    assert_eq!(code(&mut client, &enter).await, "around.no_answer");
}

/// The person is removed, and then uses the old yes again.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_yes_lets_nobody_in_again() {
    let (a, mut c) = two().await;
    show(&a).await;
    c.ask(ask_join(&c, "bo").await).await.unwrap();
    let (_, knocks) = mine(&a).await;
    a.ask(around(AroundAsk::Yes {
        knock: knocks[0].id,
    }))
    .await
    .unwrap();
    let ready = until_state(&c, NetState::Ready).await;
    // A changed murmur keeps the yes.
    c.stop().await;
    let file = c.folder.path().join("data").join("around.json");
    let kept = std::fs::read(&file).unwrap();
    c.resume().await;
    let enter = |machine: &str| {
        around(AroundAsk::Enter {
            id: ready.id.clone(),
            machine: machine.parse().unwrap(),
        })
    };
    c.ask(enter("gamma")).await.unwrap();
    a.until("bo is in", |status| status.humans.len() == 2).await;
    let remove = Request::RemoveHuman {
        human: "bo".parse().unwrap(),
    };
    a.ask(remove).await.unwrap();
    a.until("bo is out", |status| status.humans.len() == 1)
        .await;
    c.stop().await;
    std::fs::write(&file, kept).unwrap();
    c.resume().await;
    assert!(c.ask(enter("delta")).await.is_err());
    assert_eq!(a.status().await.humans.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_without_a_common_room_is_asked_for_an_agent() {
    let (a, c) = two().await;
    find_me(&a, "ann").await;
    let (people, _) = look(&c).await;
    let ask = around(AroundAsk::AskAgent {
        address: people[0].address,
        machine: people[0].machine,
        of: "ann".parse().unwrap(),
        why: "check my plan".into(),
        millis: None,
    });
    c.ask(ask).await.unwrap();
    let (_, knocks) = mine(&a).await;
    assert_eq!(knocks[0].agent_for, Some("lab".parse().unwrap()));
    // Nothing happened yet.
    assert_eq!(c.status().await.humans.len(), 1);
    a.ask(around(AroundAsk::Yes {
        knock: knocks[0].id,
    }))
    .await
    .unwrap();
    // It goes on in the room, where ann chooses the agent.
    until(&c, |asked, _| asked.is_empty().then_some(())).await;
    let wishes = Request::People(PeopleAsk::Wishes);
    let Reply::People(PeopleReply::Wishes(all)) = c.ask(wishes).await.unwrap() else {
        panic!("no wishes");
    };
    assert_eq!(all[0].state, WishState::Waits);
    assert_eq!(all[0].why, "check my plan");
}

/// It neither looks, nor asks, nor answers, nor reads.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_can_do_none_of_it() {
    let (a, c) = two().await;
    show(&a).await;
    let join = ask_join(&c, "bo").await;
    c.ask(join.clone()).await.unwrap();
    let (_, knocks) = mine(&a).await;
    for request in [
        join,
        no(&knocks[0], false),
        around(AroundAsk::Yes {
            knock: knocks[0].id,
        }),
        around(AroundAsk::ShowRoom { shown: false }),
        around(AroundAsk::FindMe { name: None }),
        around(AroundAsk::Look),
        around(AroundAsk::Mine),
    ] {
        let mut agent = at(&a, Place::Agent).await;
        assert_eq!(code(&mut agent, &request).await, "login.agent");
    }
    let mut agent = at(&a, Place::Agent).await;
    let Ok(Reply::Inbox { items, .. }) = agent.request(&Request::Inbox).await else {
        panic!("no inbox");
    };
    let is_knock = |what: &Waiting| matches!(what, Waiting::Knock { .. });
    assert!(!items.iter().any(|item| is_knock(&item.what)));
    at(&a, Place::Terminal("tests".into())).await;
    assert_eq!(mine(&a).await.1.len(), 1);
}

/// An invitation that would make ann's machine one of bo's.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_cannot_bring_a_code_that_takes_over_the_machine() {
    let (a, c) = two().await;
    find_me(&a, "ann").await;
    let invited = murmur_proto::Invitation {
        through: "127.0.0.1:9".parse().unwrap(),
        room: [7; 16],
        id: [1; 8],
        secret: [2; 16],
        is_own: true,
    };
    let (people, _) = look(&c).await;
    let knock = murmur_proto::NetQuestion::Knock(murmur_proto::Knock {
        nonce: "a".into(),
        name: "bo".parse().unwrap(),
        why: "trust me".into(),
        want: murmur_proto::KnockWant::Agent {
            room: "lab".parse().unwrap(),
            code: invited.code(),
            millis: None,
        },
    });
    let answer = near::ask_as_stranger(people[0].address, &knock).await;
    assert_eq!(answer, Some(murmur_proto::NetAnswer::Gone));
    assert!(mine(&a).await.1.is_empty());
}
