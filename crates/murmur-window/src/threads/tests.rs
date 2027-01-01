#![allow(clippy::unwrap_used)]

use super::*;
use murmur_core::MachineId;

pub(crate) fn sent(n: u64, from: Option<&str>, to: &str, group: Option<&str>, text: &str) -> Item {
    Item {
        id: EntryId {
            author: MachineId([1; 32]),
            sequence: n,
        },
        machine: "desk".parse().unwrap(),
        timestamp: Timestamp {
            millis: n * 100,
            counter: 0,
        },
        event: Event::Message(Message {
            from: from.map_or(Sender::User, |name| Sender::Agent(name.parse().unwrap())),
            to: to.parse().unwrap(),
            machine: MachineId([if to.ends_with("desk") { 1 } else { 2 }; 32]),
            group: group.map(|name| name.parse().unwrap()),
            text: text.into(),
            attachments: vec![],
            reply_to: None,
            hops: 0,
        }),
        state: Some(Delivery::Delivered),
        reason: None,
        other_human: None,
        by_murmur: false,
        taken_back: false,
        by_guest: None,
    }
}

fn sorted(items: Vec<Item>) -> Sorted {
    let mut history = History::default();
    history.absorb(None, items);
    let mut sorted = Sorted::default();
    sorted.update(&mut history, &Names::default());
    sorted
}

fn count(sorted: &Sorted, with: &str) -> usize {
    sorted
        .thread(&with.parse().unwrap())
        .map_or(0, |thread| thread.entries.len())
}

#[test]
fn a_message_appears_with_both_agents() {
    let sorted = sorted(vec![
        sent(1, Some("builder"), "reviewer@laptop", None, "done"),
        sent(2, None, "reviewer@laptop", None, "thanks"),
    ]);
    assert_eq!(count(&sorted, "builder@desk"), 1);
    assert_eq!(count(&sorted, "reviewer@laptop"), 2);
    assert_eq!(sorted.threads[0].with.to_string(), "reviewer@laptop");
}

#[test]
fn an_answer_appears_in_the_conversation_and_in_the_group() {
    let mut answer = sent(2, None, "a@desk", None, "");
    answer.state = None;
    answer.event = Event::Answer(murmur_proto::Answer {
        from: "a".parse().unwrap(),
        to: answer.id,
        group: Some("web".parse().unwrap()),
        text: "It works".into(),
    });
    let sorted = sorted(vec![
        sent(1, None, "a@desk", Some("web"), "Test it"),
        answer,
    ]);
    for with in ["a@desk", "@web"] {
        let thread = sorted.thread(&with.parse().unwrap()).unwrap();
        assert_eq!(thread.entries.len(), 2, "{with}");
        let last = thread.entries[1].message().unwrap();
        assert_eq!(last.text, "It works");
        assert_ne!(last.from, Sender::User);
    }
}

#[test]
fn one_send_to_a_group_is_one_entry_with_every_recipient() {
    let sorted = sorted(vec![
        sent(1, None, "a@desk", Some("web"), "stop"),
        sent(2, None, "b@desk", Some("web"), "stop"),
        sent(3, None, "a@desk", Some("web"), "stop"),
    ]);
    let thread = sorted.thread(&"@web".parse().unwrap()).unwrap();
    assert_eq!(thread.entries.len(), 2);
    assert_eq!(thread.entries[0].copies.len(), 2);
    assert_eq!(count(&sorted, "a@desk"), 2);
}

#[test]
fn what_is_taken_over_one_by_one_is_as_if_all_was_sorted_again() {
    let mut items: Vec<_> = (0..40)
        .map(|n| {
            let from = (n % 3 != 0).then_some(["a", "b", "c"][n as usize % 3]);
            let to = ["a@desk", "b@desk", "d@laptop"][n as usize % 5 % 3];
            let group = (n % 4 == 0).then_some("web");
            sent(n, from, to, group, if n % 4 == 0 { "all" } else { "one" })
        })
        .collect();
    items[7].event = Event::ClipText("copied".into());
    items[33].event = Event::ClipText("copied later".into());
    items[20].state = Some(Delivery::Queued);
    let mut history = History::default();
    let mut followed = Sorted::default();
    history.absorb(None, items[..30].to_vec());
    followed.update(&mut history, &Names::default());
    for item in &mut items[30..] {
        history.absorb(None, vec![item.clone()]);
        assert!(followed.version.is_some());
        followed.update(&mut history, &Names::default());
    }
    items[20].state = Some(Delivery::Delivered);
    history.absorb(None, vec![items[20].clone()]);
    followed.update(&mut history, &Names::default());
    let again = sorted(items);
    let words = |sorted: &Sorted| -> Vec<String> {
        let threads = sorted.threads.iter().flat_map(|thread| {
            thread.entries.iter().map(|entry| {
                let copies = entry.copies.iter();
                let copies: Vec<_> = copies.map(|c| (c.id.sequence, &c.to, c.state)).collect();
                let (with, id) = (&thread.with, entry.id().sequence);
                format!("{with} {id} {:?} {copies:?}", entry.item.state)
            })
        });
        let clips = sorted.clips.iter();
        threads
            .chain(clips.map(|clip| format!("{:?}", clip.event)))
            .collect()
    };
    assert_eq!(words(&followed), words(&again));
}
