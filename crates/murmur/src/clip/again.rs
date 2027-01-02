//! Whether what was just shared is only the last copy once more.

use murmur_client::Client;
use murmur_proto::{Event, Item, Reply, Request};

/// Among so many entries of the history the last copy is looked for.
const RECENT: u16 = 200;

/// When it was copied first, in milliseconds. Asked after it was shared, since only the daemon
/// knows the contents of files.
pub(super) async fn first_copied(client: &mut Client) -> Option<u64> {
    let recent = Request::History {
        before: None,
        limit: RECENT,
        with: None,
    };
    match client.request(&recent).await.ok()? {
        Reply::Items { items } => first(&items),
        _ => None,
    }
}

/// `items` begin with the newest, which is what was just shared.
fn first(items: &[Item]) -> Option<u64> {
    let is_clip = |item: &&Item| {
        let is_clip = matches!(item.event, Event::ClipText(_) | Event::ClipFiles(_));
        is_clip && item.other_human.is_none()
    };
    let clips: Vec<&Item> = items.iter().filter(is_clip).collect();
    let (now, before) = clips.split_first()?;
    // On this clipboard is what was copied here last, or what was pasted here since.
    let here = before.iter().position(|clip| clip.machine == now.machine);
    let mut places = [Some(0), here].into_iter().flatten();
    let is_same = |place: &usize| {
        before
            .get(*place)
            .is_some_and(|clip| clip.event == now.event)
    };
    let place = places.find(is_same)?;
    let run = before[place..].iter();
    let oldest = run.take_while(|clip| clip.event == now.event).last()?;
    Some(oldest.timestamp.millis)
}

#[cfg(test)]
mod tests {
    use murmur_core::{MachineId, Timestamp};
    use murmur_proto::EntryId;

    use super::*;

    /// Newest first: the machine and the text.
    fn first_of(clips: &[(&str, &str)]) -> Option<u64> {
        let count = clips.len() as u64;
        let items = (0..).zip(clips).map(|(n, (machine, text))| Item {
            id: EntryId {
                author: MachineId([1; 32]),
                sequence: count - n,
            },
            machine: machine.parse().unwrap(),
            timestamp: Timestamp {
                millis: count - n,
                counter: 0,
            },
            event: Event::ClipText((*text).into()),
            state: None,
            reason: None,
            other_human: None,
            by_murmur: false,
            taken_back: false,
            by_guest: None,
        });
        first(&items.collect::<Vec<_>>())
    }

    #[test]
    fn the_last_copy_again_has_the_time_of_its_first() {
        let (a, b) = (("desk", "a"), ("desk", "b"));
        assert_eq!(first_of(&[]), None);
        assert_eq!(first_of(&[a]), None);
        assert_eq!(first_of(&[a, b, a]), None, "it was copied anew");
        assert_eq!(first_of(&[a, a, b]), Some(2));
        assert_eq!(first_of(&[a, a, a, b]), Some(2));
        // Pasted here before, or not pasted here.
        let (from, other) = (("laptop", "a"), ("laptop", "b"));
        assert_eq!(first_of(&[a, from, b]), Some(2));
        assert_eq!(first_of(&[a, other, a]), Some(1));
    }
}
