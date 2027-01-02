//! Shows on every screen how far a file is.

use std::time::{Duration, Instant};

use murmur_net::{NetError, Peer};
use murmur_proto::{Attachment, Direction, Event, Failure, Item, Moving, Transfer, TransferSet};

use super::RECENT;
use crate::{DaemonError, hub::Hub, log::Carried};

const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// Numbers that a page can read exactly.
const MAX_ID: u64 = (1 << 52) - 1;

/// The files that were copied or sent together with this one. Both machines have the
/// entry, so both know all of them from the start.
fn set_of(hub: &Hub, file: &Attachment) -> Option<Box<TransferSet>> {
    let recent = hub.with(|active| active.engine.history(None, RECENT));
    recent.ok()?.iter().find_map(|item| in_entry(item, file))
}

fn in_entry(item: &Item, file: &Attachment) -> Option<Box<TransferSet>> {
    let files = match &item.event {
        Event::ClipFiles(files) => files,
        Event::Message(message) => &message.attachments,
        _ => return None,
    };
    let at = files.iter().position(|one| one.hash == file.hash)?;
    let sizes: Vec<_> = files.iter().map(|one| one.size).collect();
    let author = item
        .id
        .author
        .0
        .iter()
        .take(8)
        .fold(0u64, |sum, byte| sum << 8 | u64::from(*byte));
    TransferSet::of((author ^ item.id.sequence) & MAX_ID, &sizes, at)
}

/// Reports a transfer now and then, and as failed if dropped before the end.
pub(super) struct Progress<'a> {
    hub: &'a Hub,
    transfer: Option<Transfer>,
    carried: Option<Carried>,
    reported: Instant,
}

impl<'a> Progress<'a> {
    pub(super) fn new(
        hub: &'a Hub,
        peer: &Peer,
        file: &Attachment,
        direction: Direction,
        done: u64,
    ) -> Self {
        // Agents see the list of transfers too, and nothing of what people write.
        let is_private =
            hub.with(|active| Ok::<_, DaemonError>(active.engine.is_between_people(&file.hash)));
        let is_private = is_private.unwrap_or(true);
        let is_picture = file.media_type.starts_with("image/") && !is_private;
        let transfer = hub.machine_name(peer.id).map(|machine| Transfer {
            id: hub.next_id(),
            direction,
            what: Moving::File,
            machine,
            name: match is_private {
                true => "a file between people".into(),
                false => file.name.clone(),
            },
            done,
            total: file.size,
            failed: false,
            cancelled: false,
            why: None,
            set: set_of(hub, file),
            picture: is_picture.then_some(file.hash),
        });
        let carried = transfer.as_ref().map(|it| Carried::begin(hub, it, file));
        Self {
            hub,
            transfer,
            carried,
            reported: Instant::now(),
        }
    }

    pub(super) fn add(&mut self, bytes: usize) {
        if let Some(transfer) = &mut self.transfer {
            transfer.done += bytes as u64;
            if transfer.done < transfer.total && self.reported.elapsed() >= PROGRESS_EVERY {
                self.reported = Instant::now();
                self.hub.moved(transfer.clone());
            }
        }
    }

    /// 0 if nobody is told about it.
    pub(super) fn id(&self) -> u64 {
        self.transfer.as_ref().map_or(0, |transfer| transfer.id)
    }

    /// It ends before all of it arrived. The Human may fetch the rest.
    pub(super) fn stopped(mut self, file: &Attachment, error: &DaemonError) {
        if let Some(transfer) = &mut self.transfer {
            let cancelled = *error == DaemonError::Cancelled;
            transfer.cancelled = cancelled;
            transfer.why = (!cancelled).then(|| Box::new(Failure::from(error)));
            if transfer.direction == Direction::Receiving {
                self.hub.stops.keep(transfer.id, file, cancelled);
            }
        }
    }

    pub(super) fn finish(mut self) {
        if let Some(mut transfer) = self.transfer.take() {
            transfer.done = transfer.total;
            self.ended(transfer);
        }
    }

    /// The other machine has all it wanted from this one, and the rest from others. On
    /// the screens the file is complete then.
    pub(super) fn shared(mut self) {
        if let Some(mut transfer) = self.transfer.take() {
            if let Some(carried) = &self.carried {
                carried.shared(self.hub, &transfer);
            }
            transfer.done = transfer.total;
            self.hub.moved(transfer);
        }
    }

    fn ended(&self, transfer: Transfer) {
        if let Some(carried) = &self.carried {
            carried.end(self.hub, &transfer);
        }
        self.hub.moved(transfer);
    }
}

impl Drop for Progress<'_> {
    fn drop(&mut self) {
        if let Some(mut transfer) = self.transfer.take() {
            transfer.failed = true;
            // Nobody said why, so its task ended with the connection.
            if transfer.why.is_none() && !transfer.cancelled {
                let lost = NetError::Lost("the connection ended".into());
                transfer.why = Some(Box::new(Failure::from(&DaemonError::from(lost))));
            }
            self.ended(transfer);
        }
    }
}

#[cfg(test)]
mod tests {
    use murmur_core::MachineId;
    use murmur_proto::EntryId;

    use super::*;

    fn file(name: u8, size: u64) -> Attachment {
        Attachment {
            hash: [name; 32],
            size,
            media_type: "text/plain".into(),
            name: name.to_string(),
        }
    }

    fn clip(files: Vec<Attachment>) -> Item {
        Item {
            id: EntryId {
                author: MachineId([9; 32]),
                sequence: 4,
            },
            machine: "desk".parse().unwrap(),
            timestamp: murmur_core::Timestamp::default(),
            event: Event::ClipFiles(files),
            state: None,
            reason: None,
            other_human: None,
            by_murmur: false,
            taken_back: false,
            by_guest: None,
        }
    }

    #[test]
    fn files_of_one_copy_are_one_set() {
        let item = clip(vec![file(1, 10), file(2, 20), file(3, 30)]);
        let set = in_entry(&item, &file(3, 30)).unwrap();
        assert_eq!((set.at, set.of, set.before, set.total), (3, 3, 30, 60));
        assert!(set.id <= MAX_ID);
        assert_eq!(in_entry(&item, &file(1, 10)).unwrap().id, set.id);
        assert_eq!(in_entry(&item, &file(4, 1)), None);
        assert_eq!(in_entry(&clip(vec![file(1, 10)]), &file(1, 10)), None);
    }
}
