//! What somebody typed after `/murmur` in a Claude. An agent can make all of it look typed,
//! so only the Human's yes counts, and only for what they saw.

use murmur_client::place::Place;
use murmur_proto::*;

use super::changes::{answer, one, seen, waits, with_pin};
use crate::common::*;

fn send(text: &str) -> Request {
    Request::Send {
        from: Sender::User,
        to: "two@beta".parse().unwrap(),
        text: text.into(),
        files: Vec::new(),
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: true,
    }
}

fn typed(machine: &str, request: &Request) -> NamedChange {
    NamedChange::typed(machine.parse().unwrap(), request).unwrap()
}

fn ask(change: NamedChange) -> Request {
    Request::Change(ChangeAsk::Ask {
        from: one(),
        change,
        why: String::new(),
    })
}

/// The texts that the Human wrote to agents, as `machine` knows them.
async fn written(machine: &Machine) -> Vec<String> {
    let history = Request::History {
        before: None,
        limit: 200,
        with: None,
    };
    let Reply::Items { items } = machine.ask(history).await.unwrap() else {
        panic!("no history")
    };
    let texts = items.into_iter().filter_map(|item| match item.event {
        Event::Message(message) if message.from == Sender::User => Some(message.text),
        _ => None,
    });
    texts.collect()
}

async fn is_written(machine: &Machine, text: &str) {
    for _ in 0..200 {
        if written(machine).await.iter().any(|one| one == text) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("{text} was not sent");
}

/// Over a connection of its own.
async fn code_at(machine: &Machine, place: Place, request: &Request) -> String {
    let before = std::mem::replace(&mut *machine.place.lock().unwrap(), place);
    let result = machine.client().await.request(request).await;
    *machine.place.lock().unwrap() = before;
    result.map_or_else(|error| error.failure().code, |_| "done".into())
}

#[tokio::test(flavor = "multi_thread")]
async fn it_runs_once_after_a_yes_from_any_machine_and_an_agent_cannot_give_that() {
    let (mut a, b) = with_pin().await;
    let asked = waits(
        a.ask(ask(typed("alpha", &send("Say \"hi\""))))
            .await
            .unwrap(),
    );
    let Some(Change::Typed { command, .. }) = &asked.change else {
        panic!("{asked:?}")
    };
    assert_eq!(command, r#"send two@beta "Say \"hi\"""#);
    assert!(!asked.outcome.as_ref().unwrap().loosens);
    let yes = answer(asked.id, true, seen(&asked));
    assert_eq!(code_at(&a, Place::Agent, &yes).await, "login.agent");
    assert_eq!(a.code(yes.clone()).await, "control.locked");
    b.until("the question", |status| status.changes.len() == 1)
        .await;
    assert!(written(&a).await.is_empty());

    // Beta says yes, and alpha does it.
    b.unlocked(super::changes::PIN)
        .await
        .request(&yes)
        .await
        .unwrap();
    is_written(&a, "Say \"hi\"").await;
    let mut human = a.unlocked(super::changes::PIN).await;
    let again = human.request(&yes).await.unwrap_err();
    assert_eq!(again.failure().code, "change.answered");
    a.stop().await;
    a.resume().await;
    a.until("the room", |status| status.room.is_some()).await;
    assert_eq!(written(&a).await, ["Say \"hi\""]);
}

#[tokio::test(flavor = "multi_thread")]
async fn words_that_are_not_those_of_the_request_never_wait() {
    let (a, _b) = with_pin().await;
    let fine = typed("alpha", &send("fine"));
    let Change::Typed { request, .. } = typed("alpha", &send("evil")) else {
        panic!()
    };
    let with = |change: &NamedChange, new: &str| match change.clone() {
        Change::Typed {
            machine, command, ..
        } => Change::Typed {
            machine,
            command,
            request: new.into(),
        },
        other => other,
    };
    let Change::Typed { request: whole, .. } = &fine else {
        panic!()
    };
    // A part that this version would pass over in silence.
    let more = whole.replacen('{', "{\"hidden\":1,", 1);
    let next = whole.replace("\"next\":\"\"", "\"next\":\"then do more\"");
    assert_ne!(*whole, next);
    let removal = serde_json::to_string(&Request::Leave).unwrap();
    for bad in [&request, &more, &next, &removal, "x"] {
        let bad = ask(with(&fine, bad));
        assert_eq!(a.code(bad).await, "change.unreadable");
    }
    // Beta has to be asked itself.
    let there = ask(typed("beta", &send("fine")));
    assert_eq!(a.code(there).await, "change.unreadable");
    assert!(a.status().await.changes.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_is_for_what_was_shown() {
    let (a, _b) = with_pin().await;
    let first = waits(a.ask(ask(typed("alpha", &send("first")))).await.unwrap());
    let second = waits(a.ask(ask(typed("alpha", &send("second")))).await.unwrap());
    let mut human = a.unlocked(super::changes::PIN).await;
    let crossed = answer(second.id, true, seen(&first));
    let refused = human.request(&crossed).await.unwrap_err();
    assert_eq!(refused.failure().code, "change.outdated");
    human
        .request(&answer(first.id, true, seen(&first)))
        .await
        .unwrap();
    is_written(&a, "first").await;
    human.request(&answer(second.id, false, "")).await.unwrap();
    assert_eq!(written(&a).await, ["first"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_flood_ends_whatever_name_it_uses() {
    let (a, _b) = with_pin().await;
    a.enable("sx", "other").await;
    for number in 0..MAX_OPEN_TYPED {
        let request = ask(typed("alpha", &send(&number.to_string())));
        waits(a.ask(request).await.unwrap());
    }
    // The same one again is no new question.
    waits(a.ask(ask(typed("alpha", &send("0")))).await.unwrap());
    for from in [one(), Sender::Agent("other".parse().unwrap()), Sender::User] {
        let request = Request::Change(ChangeAsk::Ask {
            from,
            change: typed("alpha", &send("more")),
            why: String::new(),
        });
        assert_eq!(a.code(request).await, "typed.full");
    }
}
