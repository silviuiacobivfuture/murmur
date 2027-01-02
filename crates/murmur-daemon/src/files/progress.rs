//! Shows on every screen how far a file is.

use std::time::{Duration, Instant};

use murmur_net::{NetError, Peer};
use murmur_proto::{Attachment, Direction, Failure, Moving, Transfer};

use crate::{DaemonError, hub::Hub};

const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// Reports a transfer now and then, and as failed if dropped before the end.
pub(super) struct Progress<'a> {
    hub: &'a Hub,
    transfer: Option<Transfer>,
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
            picture: is_picture.then_some(file.hash),
        });
        Self {
            hub,
            transfer,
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
            self.hub.moved(transfer);
        }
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
            self.hub.moved(transfer);
        }
    }
}
