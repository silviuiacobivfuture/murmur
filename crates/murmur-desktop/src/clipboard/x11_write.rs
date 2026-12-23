//! Owning the X11 clipboard: answers other programs until one of them copies
//! something else.

use std::{
    collections::HashMap,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use x11rb::{
    COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE,
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt, CreateWindowAux, EventMask,
            PropMode, Property, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
            SelectionRequestEvent, Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use super::{
    Clip, Content, uri,
    x11_read::{GNOME_FILES, PNG, SECRET_HINT, URI_LIST},
};
use crate::{
    DesktopError,
    x11::{self, XError},
};

/// Contents above this size are sent in parts of this size.
const PART: usize = 256 * 1024;
/// Limits what programs that stop reading halfway can leave behind.
const MAX_TRANSFERS: usize = 16;
const ABANDONED: Duration = Duration::from_secs(30);

pub(super) struct Owner {
    shared: Arc<Shared>,
    clipboard: Atom,
}

struct Shared {
    connection: RustConnection,
    window: Window,
    /// What is on offer. `None` once another program has taken over.
    offer: Mutex<Option<Offer>>,
    changed: Condvar,
}

struct Offer {
    formats: Vec<(Atom, Arc<Vec<u8>>)>,
}

/// Contents on their way to one program in parts.
struct Transfer {
    bytes: Arc<Vec<u8>>,
    sent: usize,
    format: Atom,
    active: Instant,
}

impl Shared {
    fn offer(&self) -> MutexGuard<'_, Option<Offer>> {
        self.offer.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Owner {
    pub fn new(display: Option<&str>) -> Result<Self, DesktopError> {
        let (connection, root) = x11::connect(display)?;
        Ok(Self::on(connection, root)?)
    }

    fn on(connection: RustConnection, root: Window) -> Result<Self, XError> {
        let window = connection.generate_id()?;
        connection.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
        )?;
        let clipboard = x11::atom(&connection, "CLIPBOARD")?;
        let targets = x11::atom(&connection, "TARGETS")?;
        let incremental = x11::atom(&connection, "INCR")?;
        let shared = Arc::new(Shared {
            connection,
            window,
            offer: Mutex::new(None),
            changed: Condvar::new(),
        });
        let server = Server {
            shared: shared.clone(),
            clipboard,
            targets,
            incremental,
            transfers: HashMap::new(),
        };
        thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || server.run())
            .map_err(|error| XError(error.to_string()))?;
        Ok(Self { shared, clipboard })
    }

    pub fn write(&mut self, clip: Clip) -> Result<(), DesktopError> {
        Ok(self.replace(clip)?)
    }

    fn replace(&self, clip: Clip) -> Result<(), XError> {
        let connection = &self.shared.connection;
        let mut formats = Vec::new();
        for (name, bytes) in formats_of(clip) {
            formats.push((x11::atom(connection, name)?, bytes));
        }
        // Held throughout, so that losing an older claim cannot clear this one.
        let mut offer = self.shared.offer();
        *offer = Some(Offer { formats });
        connection.set_selection_owner(self.shared.window, self.clipboard, CURRENT_TIME)?;
        let owner = connection.get_selection_owner(self.clipboard)?.reply()?;
        if owner.owner != self.shared.window {
            *offer = None;
            return Err(XError("another program took the clipboard first".into()));
        }
        Ok(())
    }

    pub fn wait(&self) {
        let mut offer = self.shared.offer();
        while offer.is_some() {
            offer = self
                .shared
                .changed
                .wait(offer)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // Its thread ends when it sees that the window is gone.
        let _ = self.shared.connection.destroy_window(self.shared.window);
        let _ = self.shared.connection.flush();
    }
}

fn formats_of(clip: Clip) -> Vec<(&'static str, Arc<Vec<u8>>)> {
    let mut formats = match clip.content {
        Content::Text(text) => {
            let text = Arc::new(text.into_bytes());
            ["UTF8_STRING", "text/plain;charset=utf-8", "text/plain"]
                .map(|name| (name, text.clone()))
                .to_vec()
        }
        Content::Image(png) => vec![(PNG, Arc::new(png))],
        Content::Files(files) => {
            let uris: Vec<_> = files.iter().map(|file| uri::encode(file)).collect();
            let list: String = uris.iter().map(|uri| format!("{uri}\r\n")).collect();
            let gnome = format!("copy\n{}", uris.join("\n"));
            vec![
                (URI_LIST, Arc::new(list.into_bytes())),
                (GNOME_FILES, Arc::new(gnome.into_bytes())),
            ]
        }
    };
    if clip.sensitive {
        formats.push((SECRET_HINT, Arc::new(b"secret".to_vec())));
    }
    formats
}

/// Runs on its own thread and sleeps until the X server has something to say.
struct Server {
    shared: Arc<Shared>,
    clipboard: Atom,
    targets: Atom,
    incremental: Atom,
    /// By the receiving window and property.
    transfers: HashMap<(Window, Atom), Transfer>,
}

impl Server {
    fn run(mut self) {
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
        let request = self.shared.connection.get_selection_owner(self.clipboard)?;
        if request.reply()?.owner != self.shared.window {
            *offer = None;
            self.shared.changed.notify_all();
        }
        Ok(())
    }

    fn answer(&mut self, request: &SelectionRequestEvent) -> Result<(), XError> {
        // Old programs leave the property empty and expect the format's name.
        let property = if request.property == NONE {
            request.target
        } else {
            request.property
        };
        let served = request.selection == self.clipboard && self.serve(request, property)?;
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
                let names = offer.formats.iter().map(|(name, _)| *name);
                let names: Vec<_> = [self.targets].into_iter().chain(names).collect();
                let kind = AtomEnum::ATOM;
                connection.change_property32(PropMode::REPLACE, window, property, kind, &names)?;
                return Ok(true);
            }
            let mut formats = offer.formats.iter();
            formats.find(|(name, _)| *name == request.target).cloned()
        };
        let Some((format, bytes)) = found else {
            return Ok(false);
        };
        if bytes.len() <= part_size(connection) {
            connection.change_property8(PropMode::REPLACE, window, property, format, &bytes)?;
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
        let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        let kind = self.incremental;
        connection.change_property32(PropMode::REPLACE, window, property, kind, &[size])?;
        let transfer = Transfer {
            bytes,
            sent: 0,
            format,
            active: Instant::now(),
        };
        self.transfers.insert((window, property), transfer);
        Ok(true)
    }

    fn send_part(&mut self, to: (Window, Atom)) -> Result<(), XError> {
        let Some(transfer) = self.transfers.get_mut(&to) else {
            return Ok(());
        };
        let connection = &self.shared.connection;
        let rest = transfer.bytes.get(transfer.sent..).unwrap_or_default();
        let part = rest.get(..part_size(connection)).unwrap_or(rest);
        let (window, property) = to;
        connection.change_property8(PropMode::REPLACE, window, property, transfer.format, part)?;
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
    PART.min(connection.maximum_request_bytes().saturating_sub(1024))
}
