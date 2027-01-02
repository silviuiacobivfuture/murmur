//! Owning the X11 clipboard: answers other programs until one of them copies
//! something else.

use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::Duration,
};

use x11rb::{
    COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE,
    connection::Connection,
    protocol::xproto::{
        Atom, ConnectionExt, CreateWindowAux, EventMask, PropMode, Window, WindowClass,
    },
    rust_connection::RustConnection,
};

use super::{Clip, formats, x11_serve::Server, x11_times};
use crate::{
    DesktopError,
    x11::{self, XError},
};

pub(super) struct Owner {
    shared: Arc<Shared>,
    display: Option<String>,
    selection: Atom,
}

pub(super) struct Shared {
    pub connection: RustConnection,
    pub window: Window,
    /// What is on offer. `None` once another program has taken over.
    offer: Mutex<Option<Offer>>,
    pub changed: Condvar,
    pub reads: Mutex<Option<Reads>>,
}

/// Whoever wants to know when a program reads.
pub(super) struct Reads {
    pub tell: mpsc::Sender<()>,
    /// A window of the only program that counts.
    pub by: Option<Window>,
}

pub(super) struct Offer {
    /// When it was copied, by the clock of the server. `CURRENT_TIME` if unknown.
    pub time: u32,
    pub formats: Vec<Format>,
}

/// Contents in one format, as another program gave them.
#[derive(Clone)]
pub(super) struct Format {
    pub name: Atom,
    /// What kind of values they are, which is mostly the name again.
    pub kind: Atom,
    /// How many bits one value has: 8, 16 or 32.
    pub unit: u8,
    pub bytes: Arc<Vec<u8>>,
}

impl Format {
    pub fn write(
        &self,
        connection: &RustConnection,
        (window, property): (Window, Atom),
        part: &[u8],
    ) -> Result<(), XError> {
        let count = part.len() / usize::from(self.unit / 8).max(1);
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        let (mode, kind, unit) = (PropMode::REPLACE, self.kind, self.unit);
        connection.change_property(mode, window, property, kind, unit, count, part)?;
        Ok(())
    }
}

/// Who may have the selection before, so that murmur takes it from nobody else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum After {
    Anyone,
    Only(Window),
}

impl Shared {
    pub fn offer(&self) -> MutexGuard<'_, Option<Offer>> {
        self.offer.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Owner {
    pub fn new(display: Option<&str>) -> Result<Self, DesktopError> {
        Self::of(display, "CLIPBOARD")
    }

    pub fn of(display: Option<&str>, selection: &str) -> Result<Self, DesktopError> {
        let (connection, root) = x11::connect(display)?;
        Ok(Self::on(connection, root, display, selection)?)
    }

    fn on(
        connection: RustConnection,
        root: Window,
        display: Option<&str>,
        selection: &str,
    ) -> Result<Self, XError> {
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
        let selection = x11::atom(&connection, selection)?;
        let shared = Arc::new(Shared {
            connection,
            window,
            offer: Mutex::new(None),
            changed: Condvar::new(),
            reads: Mutex::new(None),
        });
        let server = Server::new(shared.clone(), selection)?;
        thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || server.run())
            .map_err(|error| XError(error.to_string()))?;
        Ok(Self {
            shared,
            display: display.map(str::to_owned),
            selection,
        })
    }

    pub fn tell_reads(&self, reads: Reads) {
        let known = &self.shared.reads;
        *known.lock().unwrap_or_else(PoisonError::into_inner) = Some(reads);
    }

    pub fn write(&mut self, clip: Clip) -> Result<(), DesktopError> {
        let formats = self.formats(clip)?;
        // Without it, others could not tell that this is newer than what they marked.
        let time = self.now();
        self.put(Offer { time, formats }, After::Anyone)?;
        Ok(())
    }

    fn now(&self) -> u32 {
        x11::time(self.display.as_deref()).unwrap_or(CURRENT_TIME)
    }

    fn formats(&self, clip: Clip) -> Result<Vec<Format>, XError> {
        let named = formats::of(clip).into_iter().map(|(name, bytes)| {
            let name = x11::atom(&self.shared.connection, name)?;
            Ok(Format {
                name,
                kind: name,
                unit: 8,
                bytes,
            })
        });
        named.collect()
    }

    /// What tells a clipboard manager that the Human copied nothing.
    fn unrecorded(&self) -> Result<Vec<Format>, XError> {
        let named = formats::UNRECORDED.into_iter().map(|(name, value)| {
            let name = x11::atom(&self.shared.connection, name)?;
            Ok(Format {
                name,
                kind: name,
                unit: 8,
                bytes: Arc::new(value.as_bytes().to_vec()),
            })
        });
        named.collect()
    }

    /// Only for a moment. `time`: when that was copied which is there before and after it, so
    /// that murmur does not take this for something that the Human copied.
    pub fn pass(&self, clip: Clip, time: u32) -> Result<(), DesktopError> {
        let formats = self.formats(clip)?;
        self.put_as_old(Offer { time, formats }, After::Anyone)?;
        Ok(())
    }

    /// Returns whether it is there: another program may have copied something meanwhile.
    pub fn put_as_old(&self, mut offer: Offer, after: After) -> Result<bool, XError> {
        let shared = &self.shared;
        for format in self.unrecorded()? {
            if offer.formats.iter().all(|known| known.name != format.name) {
                offer.formats.push(format);
            }
        }
        x11_times::say(&shared.connection, shared.window, offer.time)?;
        match self.put(offer, after) {
            Ok(()) => Ok(true),
            Err(_) if after != After::Anyone && !self.is_here()? => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub fn window(&self) -> Window {
        self.shared.window
    }

    pub fn is_here(&self) -> Result<bool, XError> {
        let connection = &self.shared.connection;
        let owner = connection.get_selection_owner(self.selection)?.reply()?;
        Ok(owner.owner == self.shared.window)
    }

    fn put(&self, new: Offer, after: After) -> Result<(), XError> {
        let connection = &self.shared.connection;
        let time = self.now();
        // Held throughout, so that losing an older claim cannot clear this one.
        let mut offer = self.shared.offer();
        // Nobody can copy between the look and the claim.
        connection.grab_server()?;
        let taken = self.take(time, after);
        connection.ungrab_server()?;
        connection.flush()?;
        if taken? {
            *offer = Some(new);
            return Ok(());
        }
        if after == After::Anyone {
            *offer = None;
        }
        Err(XError("another program took the clipboard first".into()))
    }

    fn take(&self, time: u32, after: After) -> Result<bool, XError> {
        let (connection, window) = (&self.shared.connection, self.shared.window);
        let owner = || -> Result<Window, XError> {
            let asked = connection.get_selection_owner(self.selection)?;
            Ok(asked.reply()?.owner)
        };
        if let After::Only(wanted) = after
            && owner()? != wanted
        {
            return Ok(false);
        }
        connection.set_selection_owner(window, self.selection, time)?;
        Ok(owner()? == window)
    }

    /// The clipboard is empty then, if it was still murmur's.
    pub fn release(&self) -> Result<(), XError> {
        let connection = &self.shared.connection;
        connection.grab_server()?;
        let is_here = self.is_here();
        if matches!(is_here, Ok(true)) {
            connection.set_selection_owner(NONE, self.selection, CURRENT_TIME)?;
        }
        connection.ungrab_server()?;
        connection.flush()?;
        *self.shared.offer() = None;
        self.shared.changed.notify_all();
        is_here.map(|_| ())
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

    /// As `wait`, but not longer than this.
    pub fn wait_for(&self, limit: Duration) {
        let offer = self.shared.offer();
        let changed = &self.shared.changed;
        let _ = changed.wait_timeout_while(offer, limit, |offer| offer.is_some());
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // Its thread ends when it sees that the window is gone.
        let _ = self.shared.connection.destroy_window(self.shared.window);
        let _ = self.shared.connection.flush();
    }
}
