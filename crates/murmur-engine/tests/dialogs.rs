//! Questions of Claude Code, asked on one machine and answered on any.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{office::*, *};
use murmur_core::Entry;
use murmur_engine::{DialogError, Engine, EngineError, Retention};
use murmur_proto::{
    Ask, Choice, Closed, Dialog, DialogReply, EntryId, Event, MAX_CHOICES, MAX_DIALOG, MAX_OFFERS,
    MAX_PICK, Offer, Permission, Pick,
};

const DAY: u64 = 24 * 60 * 60 * 1000;

fn choice(text: &str, several: bool) -> Choice {
    let offer = |label: &str| Offer {
        label: label.into(),
        description: String::new(),
    };
    Choice {
        text: text.into(),
        header: "Colour".into(),
        options: vec![offer("Red"), offer("Blue")],
        several,
    }
}

fn questions() -> Ask {
    Ask::Questions(vec![
        choice("Which one?", false),
        choice("Which ones?", true),
    ])
}

fn pick(options: &[u8], other: &str) -> Pick {
    Pick {
        options: options.to_vec(),
        other: other.into(),
        notes: String::new(),
    }
}

/// Fits `questions`.
fn picks(first: u8) -> DialogReply {
    DialogReply::Picks(vec![pick(&[first], ""), pick(&[0, 1], "Green")])
}

fn open_one(engine: &mut Engine) -> EntryId {
    engine.open_dialog("sa", questions(), 2_000).unwrap()
}

fn listed(engine: &Engine) -> Vec<EntryId> {
    engine.dialogs().iter().map(|item| item.id).collect()
}

fn is_closed<T: std::fmt::Debug>(result: Result<T, EngineError>) -> bool {
    matches!(result, Err(EngineError::Dialog(DialogError::Closed)))
}

/// An entry of `seed`'s machine that comes next, whatever it claims.
fn next(engine: &Engine, seed: u8, event: &Event) -> Entry {
    let sequence = engine.versions().seen(key(seed).id()) + 1;
    let mut entry = forge(seed, sequence, 3_000, event);
    entry.lasting = false;
    sign(seed, &mut entry);
    entry
}

fn answer_by(engine: &mut Engine, seed: u8, dialog: EntryId, reply: DialogReply) {
    let entry = next(engine, seed, &Event::DialogAnswer { dialog, reply });
    assert_eq!(engine.receive(vec![entry], 3_000).unwrap(), 1);
}

#[test]
fn an_answer_from_another_machine_reaches_the_one_that_asked() {
    let (mut a, mut b, mut c) = trio();
    let id = open_one(&mut a.engine);
    sync(&mut a.engine, &mut b.engine);
    sync(&mut a.engine, &mut c.engine);
    let item = b.engine.dialogs().remove(0);
    let expected = Event::Dialog(Dialog {
        from: "one".parse().unwrap(),
        ask: questions(),
    });
    assert_eq!((item.id, &item.event), (id, &expected));
    assert!(
        a.engine.questions().is_empty(),
        "older screens cannot read it"
    );

    b.engine.answer_dialog(id, picks(1), 3_000).unwrap();
    // Whoever answered sees no question any more, though it is not closed yet.
    assert!(listed(&b.engine).is_empty());
    assert!(is_closed(b.engine.answer_dialog(id, picks(0), 3_000)));
    sync(&mut a.engine, &mut b.engine);
    let (answer, reply) = a.engine.dialog_reply(id).unwrap();
    assert_eq!((answer.author, reply), (key(2).id(), picks(1)));
    assert_eq!(a.engine.dialog_end(id), None);
    let how = Closed::Murmur(answer);
    for _ in 0..2 {
        a.engine.close_dialog(id, how, 4_000).unwrap();
    }
    let written = a.engine.versions().clone();
    a.engine.close_dialog(id, Closed::Cancelled, 4_000).unwrap();
    assert_eq!(*a.engine.versions(), written, "it was closed again");
    sync(&mut a.engine, &mut b.engine);
    sync(&mut a.engine, &mut c.engine);
    let (a, b, c) = (a.restart(), b.restart(), c.restart());
    for machine in [&a, &b, &c] {
        assert!(listed(&machine.engine).is_empty());
        assert_eq!(machine.engine.dialog_end(id), Some(how));
        assert_eq!(machine.engine.dialog_reply(id), Some((answer, picks(1))));
    }
    assert!(a.engine.own_dialogs().is_empty());
}

#[test]
fn two_answers_at_once_end_the_same_everywhere() {
    for first in [2, 3] {
        let (mut a, mut b, mut c) = trio();
        let id = open_one(&mut a.engine);
        sync(&mut a.engine, &mut b.engine);
        sync(&mut a.engine, &mut c.engine);
        b.engine.answer_dialog(id, picks(0), 3_000).unwrap();
        c.engine.answer_dialog(id, picks(1), 3_000).unwrap();
        for seed in if first == 2 { [2, 3] } else { [3, 2] } {
            let other = if seed == 2 { &mut b } else { &mut c };
            sync(&mut a.engine, &mut other.engine);
        }
        // The first to arrive counts, not the first by name or time.
        let (answer, _) = a.engine.dialog_reply(id).unwrap();
        assert_eq!(answer.author, key(first).id());
        a.engine
            .close_dialog(id, Closed::Murmur(answer), 4_000)
            .unwrap();
        for _ in 0..2 {
            sync(&mut a.engine, &mut b.engine);
            sync(&mut a.engine, &mut c.engine);
        }
        for machine in [a.restart(), b.restart(), c.restart()] {
            let end = machine.engine.dialog_end(id);
            assert_eq!(end, Some(Closed::Murmur(answer)));
            assert_eq!(machine.engine.dialog_reply(id).unwrap().0, answer);
        }
    }
}

#[test]
fn only_an_answer_that_fits_counts() {
    let (mut a, _b) = pair();
    let id = open_one(&mut a.engine);
    let good = || pick(&[0], "");
    let long = Pick {
        notes: "n".repeat(MAX_PICK + 1),
        ..good()
    };
    for wrong in [
        vec![good()],
        vec![good(), good(), good()],
        vec![good(), pick(&[], "")],
        vec![good(), pick(&[], " \n")],
        vec![good(), pick(&[2], "")],
        vec![good(), pick(&[1, 1], "")],
        vec![pick(&[0, 1], ""), good()],
        vec![pick(&[0], "Green"), good()],
        vec![good(), long],
    ] {
        let reply = DialogReply::Picks(wrong);
        let refused = a.engine.answer_dialog(id, reply.clone(), 3_000);
        let expected = Err(EngineError::Dialog(DialogError::Invalid));
        assert_eq!(refused, expected, "{reply:?}");
        // A machine that does not check changes nothing either.
        answer_by(&mut a.engine, 2, id, reply);
    }
    answer_by(&mut a.engine, 2, id, DialogReply::Allow(true));
    assert_eq!(a.engine.dialog_reply(id), None);
    assert_eq!(listed(&a.engine), [id]);
    let own = DialogReply::Picks(vec![pick(&[], "Green"), pick(&[], "None")]);
    a.engine.answer_dialog(id, own, 3_000).unwrap();
}

#[test]
fn an_answer_can_arrive_before_the_dialog() {
    let (mut a, mut b, mut c) = trio();
    let id = open_one(&mut a.engine);
    sync(&mut a.engine, &mut b.engine);
    let wrong = DialogReply::Allow(true);
    let entry = next(
        &c.engine,
        2,
        &Event::DialogAnswer {
            dialog: id,
            reply: wrong,
        },
    );
    assert_eq!(c.engine.receive(vec![entry], 3_000).unwrap(), 1);
    answer_by(&mut c.engine, 2, id, picks(0));
    assert!(listed(&c.engine).is_empty());
    let from_a = a.engine.missing_from(c.engine.versions(), 50).unwrap();
    c.engine.receive(from_a, 3_000).unwrap();
    assert_eq!(c.engine.dialog_reply(id).unwrap().1, picks(0));
    assert!(listed(&c.engine).is_empty());
}

#[test]
fn late_and_foreign_answers_do_nothing() {
    let (mut a, mut b) = pair();
    let id = open_one(&mut a.engine);
    sync(&mut a.engine, &mut b.engine);
    a.engine.close_dialog(id, Closed::Terminal, 3_000).unwrap();
    // Beta does not know that yet.
    b.engine.answer_dialog(id, picks(0), 3_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.dialog_reply(id), None);
        assert_eq!(engine.dialog_end(id), Some(Closed::Terminal));
    }
    assert!(is_closed(a.engine.answer_dialog(id, picks(0), 3_000)));
    let unknown = EntryId { sequence: 99, ..id };
    assert!(is_closed(a.engine.answer_dialog(unknown, picks(0), 3_000)));

    // Another Human neither sees one nor can answer or close it.
    let (mut a, mut b, mut c) = office();
    let id = open_one(&mut a.engine);
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    assert!(listed(&b.engine).is_empty());
    assert_eq!(listed(&c.engine), [id]);
    assert!(is_closed(b.engine.answer_dialog(id, picks(0), 3_000)));
    answer_by(&mut a.engine, 2, id, picks(0));
    // Nor can another machine of the same Human close it.
    let how = Closed::Terminal;
    for seed in [2, 3] {
        let entry = next(&a.engine, seed, &Event::DialogClosed { dialog: id, how });
        assert_eq!(a.engine.receive(vec![entry], 3_000).unwrap(), 1);
    }
    assert!(c.engine.close_dialog(id, how, 3_000).is_err());
    assert_eq!(listed(&a.engine), [id]);
    assert_eq!(a.engine.dialog_reply(id), None);
}

/// Both answered at almost the same time, and only Claude knows who was first.
#[test]
fn the_terminal_can_correct_who_was_first() {
    let (mut a, mut b) = pair();
    let id = open_one(&mut a.engine);
    a.engine.answer_dialog(id, picks(0), 3_000).unwrap();
    let (answer, _) = a.engine.dialog_reply(id).unwrap();
    for how in [
        Closed::Murmur(answer),
        Closed::Terminal,
        Closed::Murmur(answer),
        Closed::Cancelled,
    ] {
        a.engine.close_dialog(id, how, 3_000).unwrap();
    }
    sync(&mut a.engine, &mut b.engine);
    for machine in [a.restart(), b.restart()] {
        assert_eq!(machine.engine.dialog_end(id), Some(Closed::Terminal));
        assert_eq!(machine.engine.dialog_reply(id), None);
    }
}

#[test]
fn what_no_screen_can_show_stays_in_the_terminal() {
    let (mut a, mut b) = pair();
    let mut open = |ask| a.engine.open_dialog("sa", ask, 2_000);
    let many = |count: usize| (0..count).map(|n| choice(&n.to_string(), false));
    let mut wide = choice("?", false);
    wide.options = vec![wide.options[0].clone(); MAX_OFFERS + 1];
    let large = choice(&"x".repeat(MAX_DIALOG), false);
    for all in [many(MAX_CHOICES + 1).collect(), vec![wide], vec![large]] {
        let refused = open(Ask::Questions(all));
        assert_eq!(refused, Err(EngineError::Dialog(DialogError::TooLarge)));
    }
    let twice = vec![choice("Same?", false), choice("Same?", true)];
    for all in [vec![], vec![choice("", false)], twice.clone()] {
        let refused = open(Ask::Questions(all));
        assert_eq!(refused, Err(EngineError::Dialog(DialogError::Invalid)));
    }
    let nobody = a.engine.open_dialog("other", questions(), 2_000);
    assert_eq!(nobody, Err(EngineError::NotEnabled));
    // One that does not check cannot make other screens show it.
    let dialog = Dialog {
        from: "one".parse().unwrap(),
        ask: Ask::Questions(twice),
    };
    let entry = next(&b.engine, 1, &Event::Dialog(dialog));
    assert_eq!(b.engine.receive(vec![entry], 3_000).unwrap(), 1);
    assert!(listed(&b.engine).is_empty());

    a.engine
        .open_dialog("sa", Ask::Questions(many(MAX_CHOICES).collect()), 2_000)
        .unwrap();
    for _ in 1..20 {
        open_one(&mut a.engine);
    }
    let refused = a.engine.open_dialog("sa", questions(), 2_000);
    assert_eq!(refused, Err(EngineError::TooManyQuestions));
}

#[test]
fn a_permission_is_allowed_or_denied() {
    let (mut a, _b) = pair();
    let ask = Ask::Permission(Permission {
        tool: "Bash".into(),
        detail: "ls".into(),
        is_cut: false,
    });
    let id = a.engine.open_dialog("sa", ask, 2_000).unwrap();
    assert!(a.engine.answer_dialog(id, picks(0), 3_000).is_err());
    let deny = DialogReply::Allow(false);
    a.engine.answer_dialog(id, deny.clone(), 3_000).unwrap();
    assert_eq!(a.engine.dialog_reply(id).unwrap().1, deny);
}

#[test]
fn an_open_dialog_survives_cleaning_and_a_restart() {
    let (mut a, mut b, mut c) = trio();
    let old = open_one(&mut a.engine);
    let open = open_one(&mut a.engine);
    let by_beta = b.engine.open_dialog("sb", questions(), 2_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    sync(&mut a.engine, &mut c.engine);
    a.engine
        .close_dialog(old, Closed::Cancelled, 3_000)
        .unwrap();
    let nothing = Retention {
        messages: Some(0),
        clips: Some(0),
        bytes: Some(0),
    };
    let now = 60 * DAY;
    a.engine.set_retention(nothing, now).unwrap();
    while a.engine.clean(now).unwrap() {}
    assert!(a.engine.entry(old).unwrap().is_none());
    assert_eq!(a.engine.dialog_end(old), Some(Closed::Cancelled));
    let mut a = a.restart();
    let mut both = listed(&a.engine);
    both.sort();
    assert_eq!(
        both,
        [open, by_beta]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
    );
    let own: Vec<_> = a.engine.own_dialogs();
    assert_eq!(own, [(open, "one".parse().unwrap())]);
    a.engine.answer_dialog(open, picks(0), now).unwrap();
    assert!(a.engine.dialog_reply(open).is_some());

    // Nobody can answer one on a machine that was removed.
    a.engine.remove(&"beta".parse().unwrap(), now).unwrap();
    assert!(listed(&a.engine).is_empty());
    assert!(is_closed(a.engine.answer_dialog(by_beta, picks(0), now)));
    while a.engine.clean(now + 9 * DAY).unwrap() {}
    assert!(a.engine.entry(by_beta).unwrap().is_none());
    assert!(a.engine.entry(open).unwrap().is_some());
}
