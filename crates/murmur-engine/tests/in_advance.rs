//! Nobody can answer what was not asked yet. Otherwise a stolen machine could
//! allow everything that is asked after it was removed.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forged::claim, *};
use murmur_core::Policy;
use murmur_engine::Engine;
use murmur_proto::{
    Ask, Choice, Closed, Delivery, DialogReply, EntryId, Event, Offer, Permission, Pick, Scope,
};

const ALLOW: DialogReply = DialogReply::Allow(true);
/// Further ahead than any clock is believed.
const FAR: u64 = 90 * 24 * 60 * 60 * 1000;

fn permission() -> Ask {
    Ask::Permission(Permission {
        tool: "Bash".into(),
        detail: "command: ls".into(),
        is_cut: false,
    })
}

fn question() -> Ask {
    let label = "Yes".to_owned();
    Ask::Questions(vec![Choice {
        text: "Really?".into(),
        header: String::new(),
        options: vec![Offer {
            label,
            description: String::new(),
        }],
        several: false,
    }])
}

fn ask(engine: &mut Engine, ask: Ask, now: u64) -> EntryId {
    engine.open_dialog("sa", ask, now).unwrap()
}

/// `seed`'s machine answers the next entries of `alpha`, whatever they will be.
fn foresee(engine: &mut Engine, seed: u8, signed: u64, event: impl Fn(EntryId) -> Event) {
    let author = key(1).id();
    let seen = engine.versions().seen(author);
    for sequence in seen + 1..=seen + 20 {
        let to = EntryId { author, sequence };
        claim(engine, seed, signed, &event(to));
    }
}

fn answer(reply: DialogReply) -> impl Fn(EntryId) -> Event {
    move |dialog| Event::DialogAnswer {
        dialog,
        reply: reply.clone(),
    }
}

#[test]
fn a_dialog_is_not_answered_in_advance() {
    let pick = Pick {
        options: vec![0],
        ..Pick::default()
    };
    let picks = DialogReply::Picks(vec![pick]);
    for (what, reply) in [(permission(), ALLOW), (question(), picks)] {
        for signed in [900, FAR] {
            let (mut a, _b) = pair();
            foresee(&mut a.engine, 2, signed, answer(reply.clone()));
            let mut a = a.restart();
            foresee(&mut a.engine, 2, signed, answer(reply.clone()));
            let id = ask(&mut a.engine, what.clone(), 2_000);
            assert_eq!(a.engine.dialog_reply(id), None);
            // The stored log is read by author, not as it arrived.
            let mut a = a.restart();
            assert_eq!(a.engine.dialog_reply(id), None);
            assert_eq!(a.engine.dialogs().len(), 1);
            // The Human still can, and that lasts.
            a.engine.answer_dialog(id, reply.clone(), 3_000).unwrap();
            let a = a.restart();
            assert_eq!(a.engine.dialog_reply(id).unwrap().1, reply);
        }
    }
}

#[test]
fn an_answer_ends_with_the_machine_that_gave_it() {
    let (mut a, mut b, mut c) = trio();
    let id = ask(&mut a.engine, permission(), 2_000);
    for other in [&mut b, &mut c] {
        sync_at(&mut a.engine, &mut other.engine, 2_000);
    }
    b.engine.answer_dialog(id, ALLOW, 3_000).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 3_000);
    sync_at(&mut a.engine, &mut c.engine, 3_000);
    assert_eq!(a.engine.dialog_reply(id).unwrap().1, ALLOW);
    a.engine.remove(&"beta".parse().unwrap(), 4_000).unwrap();
    assert_eq!(a.engine.dialog_reply(id), None);
    // The question is open again, on every screen.
    sync_at(&mut a.engine, &mut c.engine, 4_000);
    assert_eq!(c.engine.dialogs().len(), 1);
    let deny = DialogReply::Allow(false);
    c.engine.answer_dialog(id, deny.clone(), 5_000).unwrap();
    sync_at(&mut a.engine, &mut c.engine, 5_000);
    let mut a = a.restart();
    let (answer, reply) = a.engine.dialog_reply(id).unwrap();
    assert_eq!((answer.author, &reply), (key(3).id(), &deny));
    // Once Claude has it, nothing changes that.
    let how = Closed::Murmur(answer);
    a.engine.close_dialog(id, how, 6_000).unwrap();
    a.engine.remove(&"gamma".parse().unwrap(), 7_000).unwrap();
    assert_eq!(a.engine.dialog_reply(id), Some((answer, deny)));
}

#[test]
fn an_honest_answer_survives_wrong_clocks_and_repeated_delivery() {
    // The clock of the machine that asks is far ahead, or far behind.
    for (theirs, ours) in [(FAR, 2_000), (2_000, FAR)] {
        let (mut a, mut b, mut c) = trio();
        let id = ask(&mut a.engine, permission(), theirs);
        b.engine
            .receive(
                a.engine.missing_from(b.engine.versions(), 50).unwrap(),
                ours,
            )
            .unwrap();
        b.engine.answer_dialog(id, ALLOW, ours).unwrap();
        // It overtakes the dialog on the way to a third machine.
        let all = b.engine.missing_from(c.engine.versions(), 50).unwrap();
        let (answers, others): (Vec<_>, _) = all
            .into_iter()
            .partition(|entry| entry.author == key(2).id());
        for entries in [&answers, &others, &answers] {
            c.engine.receive(entries.clone(), ours).unwrap();
        }
        assert!(c.engine.dialogs().is_empty(), "it is answered there");
        for _ in 0..2 {
            a.engine.receive(answers.clone(), theirs + 1_000).unwrap();
        }
        assert_eq!(a.engine.dialog_reply(id).unwrap().1, ALLOW);
        let a = a.restart();
        assert_eq!(a.engine.dialog_reply(id).unwrap().1, ALLOW);
    }
}

/// The same for messages that wait until the Human allows them.
#[test]
fn a_message_is_not_allowed_in_advance() {
    for signed in [900, FAR] {
        let (mut a, mut b, _c) = trio();
        let scope = Scope::Machine("beta".parse().unwrap());
        b.engine
            .set_policy(&scope, Some(Policy::Ask), 1_000)
            .unwrap();
        let foresee = |engine: &mut Engine| {
            foresee(engine, 3, signed, |message| Event::Decision {
                message,
                allow: true,
            });
        };
        foresee(&mut b.engine);
        let mut b = b.restart();
        foresee(&mut b.engine);
        b.engine.remove(&"gamma".parse().unwrap(), 2_000).unwrap();
        let id = send_at(&mut a.engine, Some("one"), "two@beta", 3_000);
        sync_at(&mut a.engine, &mut b.engine, 3_000);
        let mut b = b.restart();
        // Whatever happens next looks at all that waits.
        b.engine.turn("sb", true, true, None, None, 4_000).unwrap();
        sync_at(&mut a.engine, &mut b.engine, 4_000);
        assert_eq!(b.engine.state(id), Some(Delivery::AwaitingApproval));
        assert_eq!(b.engine.approvals().len(), 1);
        // The Human allows it on another machine.
        a.engine.decide(id, true, 5_000).unwrap();
        sync_at(&mut a.engine, &mut b.engine, 5_000);
        assert_eq!(b.engine.state(id), Some(Delivery::Ready));
    }
}
