//! Answers the programs that read what murmur has on the X11 clipboard.

use std::{
    collections::HashMap,
    sync::{Arc, PoisonError},
    time::{Duration, Instant},
};

use x11rb::{
    NONE,
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt, EventMask, PropMode,
            Property, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, SelectionRequestEvent, Window,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use super::{
    x11_client,
    x11_write::{Format, Shared},
};
use crate::x11::{self, XError};

/// Contents above this size are sent in parts of this size.
const PART: usize = 256 * 1024;
/// Limits what programs that stop reading halfway can leave behind.
const MAX_TRANSFERS: usize = 16;
const ABANDONED: Duration = Duration::from_secs(30);

/// Contents on their way to one program in parts.
struct Transfer {
    format: Format,
    sent: usize,
    active: Instant,
}

/// Runs on its own thread and sleeps until the X server has something to say.
pub(super) struct Server {
    shared: Arc<Shared>,
    selection: Atom,
    targets: Atom,
    timestamp: Atom,
    incremental: Atom,
    /// By the receiving window and property.
    transfers: HashMap<(Window, Atom), Transfer>,
    /// Whether a program is the one whose reading counts, by the window that is meant and the
    /// first window number of the program.
    readers: HashMap<(Window, u32), bool>,
}

impl Server {
    pub fn new(shared: Arc<Shared>, selection: Atom) -> Result<Self, XError> {
        let atom = |name| x11::atom(&shared.connection, name);
        Ok(Self {
            selection,
            targets: atom("TARGETS")?,
            timestamp: atom("TIMESTAMP")?,
            incremental: atom("INCR")?,
            transfers: HashMap::new(),
            readers: HashMap::new(),
            shared,
        })
    }

    pub fn run(mut self) {
        while let Ok(event) = self.shared.connection.wait_for_event() {
            let handled = match event {
                Event::DestroyNotify(event) if event.window == self.shared.window => break,
                Event::SelectionRequest(event) => self.answer(&event),
                Event::PropertyNotify(event) if event.state == Property::DELETE => {
                    self.send_part((event.window, event.atom))
                }
                Event::SelectionClear(_) => self.lost(),
                // Includes errors about windows that closed before our answer.
                _ => Ok(()),
            };
            // One failed answer must not end the others. If the connection
            // itself is broken, waiting for the next event ends the loop.
            let _ = handled;
        }
        *self.shared.offer() = None;
        self.shared.changed.notify_all();
    }

    /// Another program copied something, unless we have copied again since.
    fn lost(&mut self) -> Result<(), XError> {
        let mut offer = self.shared.offer();
        let request = self.shared.connection.get_selection_owner(self.selection)?;
        if request.reply()?.owner != self.shared.window {
            *offer = None;
            self.shared.changed.notify_all();
        }
        Ok(())
    }

    /// Tells it if this is the program whose reading counts. A clipboard manager is not.
    fn is_read(&mut self, window: Window) {
        let shared = &self.shared;
        let reads = shared.reads.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(reads) = reads.as_ref() else {
            return;
        };
        let connection = &shared.connection;
        let counts = reads.by.is_none_or(|wanted| {
            let program = (wanted, x11_client::first(connection, window));
            let known = self.readers.entry(program);
            *known.or_insert_with(|| x11_client::is_same(connection, wanted, window))
        });
        if counts {
            let _ = reads.tell.send(());
        }
    }

    fn answer(&mut self, request: &SelectionRequestEvent) -> Result<(), XError> {
        // Old programs leave the property empty and expect the format's name.
        let property = if request.property == NONE {
            request.target
        } else {
            request.property
        };
        let ours = request.selection == self.selection;
        let served = ours && self.serve(request, property)?;
        let answer = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property: if served { property } else { NONE },
        };
        let connection = &self.shared.connection;
        connection.send_event(false, request.requestor, EventMask::NO_EVENT, answer)?;
        Ok(connection.flush()?)
    }

    fn serve(&mut self, request: &SelectionRequestEvent, property: Atom) -> Result<bool, XError> {
        let connection = &self.shared.connection;
        let window = request.requestor;
        let found = {
            let offer = self.shared.offer();
            let Some(offer) = offer.as_ref() else {
                return Ok(false);
            };
            if request.target == self.targets {
                let names = offer.formats.iter().map(|format| format.name);
                let first = [self.targets, self.timestamp];
                let first = first.into_iter().take(1 + usize::from(offer.time != 0));
                let names: Vec<_> = first.chain(names).collect();
                let kind = AtomEnum::ATOM;
                connection.change_property32(PropMode::REPLACE, window, property, kind, &names)?;
                return Ok(true);
            }
            if request.target == self.timestamp && offer.time != 0 {
                let (kind, time) = (AtomEnum::INTEGER, [offer.time]);
                connection.change_property32(PropMode::REPLACE, window, property, kind, &time)?;
                return Ok(true);
            }
            let mut formats = offer.formats.iter();
            formats
                .find(|format| format.name == request.target)
                .cloned()
        };
        let Some(format) = found else {
            return Ok(false);
        };
        self.is_read(window);
        let connection = &self.shared.connection;
        if format.bytes.len() <= part_size(connection) {
            format.write(connection, (window, property), &format.bytes)?;
            return Ok(true);
        }

        self.transfers
            .retain(|_, transfer| transfer.active.elapsed() < ABANDONED);
        if self.transfers.len() >= MAX_TRANSFERS {
            return Ok(false);
        }
        // The receiver deletes the property to ask for each part.
        let watch = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        connection.change_window_attributes(window, &watch)?;
        let size = u32::try_from(format.bytes.len()).unwrap_or(u32::MAX);
        let kind = self.incremental;
        connection.change_property32(PropMode::REPLACE, window, property, kind, &[size])?;
        let transfer = Transfer {
            format,
            sent: 0,
            active: Instant::now(),
        };
        self.transfers.insert((window, property), transfer);
        Ok(true)
    }

    fn send_part(&mut self, to: (Window, Atom)) -> Result<(), XError> {
        if !self.transfers.contains_key(&to) {
            return Ok(());
        }
        self.is_read(to.0);
        let Some(transfer) = self.transfers.get_mut(&to) else {
            return Ok(());
        };
        let connection = &self.shared.connection;
        let rest = transfer
            .format
            .bytes
            .get(transfer.sent..)
            .unwrap_or_default();
        let part = rest.get(..part_size(connection)).unwrap_or(rest);
        let (window, _) = to;
        transfer.format.write(connection, to, part)?;
        connection.flush()?;
        transfer.sent += part.len();
        transfer.active = Instant::now();
        if part.is_empty() {
            // The empty part told the receiver that this was all.
            self.transfers.remove(&to);
            if !self.transfers.keys().any(|(other, _)| *other == window) {
                let ignore = ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT);
                connection.change_window_attributes(window, &ignore)?;
                connection.flush()?;
            }
        }
        Ok(())
    }
}

/// Some servers accept less than `PART` in one request.
fn part_size(connection: &RustConnection) -> usize {
    let most = PART.min(connection.maximum_request_bytes().saturating_sub(1024));
    // Values of 32 bits must stay whole.
    most - most % 4
}
