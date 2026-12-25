//! Shows on every screen how far a file is.

use std::time::{Duration, Instant};

use murmur_net::Peer;
use murmur_proto::{Attachment, Direction, Moving, Transfer};

use crate::hub::Hub;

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
        let transfer = hub.machine_name(peer.id).map(|machine| Transfer {
            id: hub.next_id(),
            direction,
            what: Moving::File,
            machine,
            name: file.name.clone(),
            done,
            total: file.size,
            failed: false,
            picture: file.media_type.starts_with("image/").then_some(file.hash),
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
            self.hub.moved(transfer);
        }
    }
}
