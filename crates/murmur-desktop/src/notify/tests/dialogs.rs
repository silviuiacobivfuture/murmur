//! What Claude Code asks, in notifications.

use murmur_proto::{Ask, Choice, Dialog};

use super::*;

fn asks(sequence: u64, questions: usize) -> Item {
    let choice = |n: usize| Choice {
        text: format!("Which\n<b>colour</b> {n}?"),
        header: String::new(),
        options: Vec::new(),
        several: false,
    };
    Item {
        id: EntryId { sequence, ..ID },
        event: Event::Dialog(Dialog {
            from: "builder".parse().unwrap(),
            ask: Ask::Questions((1..=questions).map(choice).collect()),
        }),
        ..item()
    }
}

#[test]
fn a_question_of_claude_is_told_after_a_while_and_withdrawn() {
    let mut s = setup();
    let start = Instant::now();
    let at = |seconds: u64| start + Duration::from_secs(seconds);
    let with = |dialogs: Vec<Item>| Status {
        dialogs,
        popups: Popups::Buttons,
        ..status()
    };
    assert_eq!(s.notifier.tell_dialogs_at(start), None);
    let (first, quick, other) = (asks(1, 3), asks(2, 1), asks(3, 1));
    let both = with(vec![first.clone(), quick]);
    s.notifier.set_dialogs_at("home", Some(&both), start);
    let next = s.notifier.tell_dialogs_at(at(4));
    assert_eq!(next, Some(Duration::from_secs(6)));
    // One was answered in the terminal, and nobody hears of it.
    let one = with(vec![first.clone()]);
    s.notifier.set_dialogs_at("home", Some(&one), at(5));
    s.notifier
        .set_dialogs_at("work", Some(&with(vec![other])), at(5));
    assert!(s.fake.log().system.is_empty());
    let next = s.notifier.tell_dialogs_at(at(10));
    assert_eq!(next, Some(Duration::from_secs(5)));
    s.notifier.set_dialogs_at("home", Some(&one), at(11));
    assert_eq!(s.notifier.tell_dialogs_at(at(15)), None);

    let shown = s.fake.log().system.clone();
    assert_eq!(shown.len(), 2, "told again, or not at all");
    assert_eq!(shown[0].title, "Fix login on laptop asks you");
    assert_eq!(shown[0].body, "Which <b>colour</b> 1?\nand 2 more");
    let subject = Subject::Dialog(first.id);
    assert_eq!(shown[0].approval, Some(subject));
    assert_eq!(subject.labels(), None, "it has buttons");

    // Only what was shown is withdrawn, and only by its own session.
    assert!(s.fake.log().closed.is_empty());
    s.notifier
        .set_dialogs_at("home", Some(&with(vec![])), at(16));
    assert_eq!(s.fake.log().closed, [subject]);
    s.notifier.set_dialogs_at("work", None, at(16));
    assert_eq!(s.fake.log().closed.len(), 2);
}

#[test]
fn a_question_of_claude_waits_for_the_next_command_without_its_text() {
    let mut s = setup();
    let start = Instant::now();
    let status = Status {
        dialogs: vec![asks(1, 1)],
        popups: Popups::Off,
        ..status()
    };
    s.notifier.set_dialogs_at("home", Some(&status), start);
    s.notifier.tell_dialogs_at(start + Duration::from_secs(10));
    assert!(s.fake.log().system.is_empty());
    let lines = take_pending(s.folder.path()).unwrap();
    assert_eq!(lines, ["Fix login on laptop asks you"]);
}
