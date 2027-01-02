//! Reading the clipboard from whichever X11 program owns it.

use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use x11rb::{
    COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ConnectionExt, CreateWindowAux, EventMask, GetPropertyReply, Property,
            Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
};

use super::{Clip, MAX_BYTES, Source, formats, x11_times, x11_write::Format};
use crate::{
    DesktopError,
    x11::{self, XError},
};

/// How long the owner may stay silent, also between parts of large contents.
const PATIENCE: Duration = Duration::from_secs(2);
/// How long it may take to say when it was copied. Without that, it counts as old.
const BRIEFLY: Duration = Duration::from_millis(300);

pub(super) const COPIED: &str = "CLIPBOARD";
pub(super) const MARKED: &str = "PRIMARY";

impl From<XError> for DesktopError {
    fn from(error: XError) -> Self {
        Self::Clipboard(error.0)
    }
}

pub(super) fn read(display: Option<&str>) -> Result<Clip, DesktopError> {
    Reader::new(display, COPIED)?.read()
}

pub(super) fn offered(display: Option<&str>, source: Source) -> Result<Vec<String>, DesktopError> {
    let name = match source {
        Source::Copied => COPIED,
        Source::Marked => MARKED,
    };
    Reader::new(display, name)?.formats()
}

/// What was marked or copied last, whichever is newer.
pub(super) fn latest(display: Option<&str>) -> Result<(Clip, Source), DesktopError> {
    let marked = Reader::new(display, MARKED)?;
    let copied = Reader::new(display, COPIED)?;
    let times = (marked.taken(display), copied.taken(display));
    if is_newer(times.0, times.1)
        && let Ok(clip) = marked.read()
    {
        return Ok((clip, Source::Marked));
    }
    let is_known = times.0.is_some() && times.1.is_some();
    match copied.read() {
        Err(DesktopError::ClipboardEmpty) => marked.read().map(|clip| (clip, Source::Marked)),
        // Nobody knows which one is newer, but only the marked one can be sent.
        Err(other @ DesktopError::ClipboardUnsupported(_)) if !is_known => marked
            .read()
            .map(|clip| (clip, Source::Marked))
            .or(Err(other)),
        other => other.map(|clip| (clip, Source::Copied)),
    }
}

/// Changes with each copy.
pub(super) fn stamp(display: Option<&str>) -> Option<u64> {
    let reader = Reader::new(display, COPIED).ok()?;
    let time = reader.taken(display).unwrap_or_default();
    Some(u64::from(reader.owner()?) << 32 | u64::from(time))
}

/// The times are of the server, which begins again at 0 after 49 days. What has no time
/// counts as old.
fn is_newer(marked: Option<u32>, copied: Option<u32>) -> bool {
    match (marked, copied) {
        (Some(marked), Some(copied)) => {
            let later = marked.wrapping_sub(copied);
            later != 0 && later < 1 << 31
        }
        (marked, _) => marked.is_some(),
    }
}

pub(super) struct Reader {
    connection: RustConnection,
    window: Window,
    selection: Atom,
    pub patience: Duration,
    /// Where the owner puts its answer.
    landing: Atom,
    incremental: Atom,
}

impl Reader {
    pub fn new(display: Option<&str>, selection: &str) -> Result<Self, DesktopError> {
        let (connection, root) = x11::connect(display)?;
        Ok(Self::on(connection, root, selection)?)
    }

    fn on(connection: RustConnection, root: Window, selection: &str) -> Result<Self, XError> {
        let window = connection.generate_id()?;
        let events = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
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
            &events,
        )?;
        Ok(Self {
            selection: x11::atom(&connection, selection)?,
            patience: PATIENCE,
            landing: x11::atom(&connection, "MURMUR_CLIPBOARD")?,
            incremental: x11::atom(&connection, "INCR")?,
            connection,
            window,
        })
    }

    fn read(&self) -> Result<Clip, DesktopError> {
        formats::choose(&self.formats()?, |format| self.get(format))
    }

    pub fn owner(&self) -> Option<Window> {
        let asked = self.connection.get_selection_owner(self.selection).ok()?;
        Some(asked.reply().ok()?.owner).filter(|owner| *owner != NONE)
    }

    /// When it was marked or copied. Many terminals do not say it, so murmur's desktop part
    /// watches as well.
    pub fn taken(&self, display: Option<&str>) -> Option<u32> {
        let owner = self.owner()?;
        if let Some(time) = x11_times::said(&self.connection, owner) {
            return Some(time).filter(|time| *time != CURRENT_TIME);
        }
        if let Some(time) = x11_times::seen(&self.connection, self.selection, owner) {
            return Some(time);
        }
        // A program of its own, since a late answer would be taken for the next one.
        let name = self.connection.get_atom_name(self.selection).ok()?.reply();
        let name = String::from_utf8(name.ok()?.name).ok()?;
        let mut asking = Self::new(display, &name).ok()?;
        asking.patience = BRIEFLY;
        // `xclip` answers every question with what was copied. If that is large and nobody
        // takes all of it, it never answers again.
        let offers = asking.formats().ok()?;
        if !offers.iter().any(|name| name == "TIMESTAMP") {
            return None;
        }
        let timestamp = x11::atom(&asking.connection, "TIMESTAMP").ok()?;
        let answer = asking.answer(timestamp).ok()??;
        // Some programs answer every question with what was copied.
        let mut values = answer.value32()?;
        values.next().filter(|time| *time != CURRENT_TIME)
    }

    /// The names of all formats on offer. Empty if the clipboard is.
    pub fn formats(&self) -> Result<Vec<String>, DesktopError> {
        let targets = x11::atom(&self.connection, "TARGETS").map_err(XError::from)?;
        let Some(bytes) = self.convert(targets)? else {
            return Ok(Vec::new());
        };
        let names = || -> Result<Vec<String>, XError> {
            // Asked for all at once, so that a long list takes one round trip.
            let requests: Vec<_> = bytes
                .as_chunks()
                .0
                .iter()
                .take(256)
                .map(|atom| u32::from_ne_bytes(*atom))
                .filter(|atom| *atom != NONE)
                .map(|atom| self.connection.get_atom_name(atom))
                .collect::<Result<_, _>>()?;
            // An atom without a name is the owner's mistake; the rest still count.
            Ok(requests
                .into_iter()
                .filter_map(|request| request.reply().ok())
                .map(|reply| String::from_utf8_lossy(&reply.name).into_owned())
                .collect())
        };
        Ok(names()?)
    }

    fn get(&self, format: &str) -> Result<Option<Vec<u8>>, DesktopError> {
        let format = x11::atom(&self.connection, format).map_err(XError::from)?;
        self.convert(format)
    }

    /// One format as it is, with the kind of its values.
    pub fn whole(&self, name: &str) -> Result<Option<Format>, DesktopError> {
        let name = x11::atom(&self.connection, name).map_err(XError::from)?;
        self.ask(name)
    }

    /// Asks the owner for one format. `None` if it has nothing to give.
    fn answer(&self, format: Atom) -> Result<Option<GetPropertyReply>, DesktopError> {
        let ask = || -> Result<(), XError> {
            self.connection.convert_selection(
                self.window,
                self.selection,
                format,
                self.landing,
                CURRENT_TIME,
            )?;
            Ok(self.connection.flush()?)
        };
        ask()?;
        let answered = self.wait(|event| match event {
            Event::SelectionNotify(event)
                if event.requestor == self.window && event.target == format =>
            {
                Some(event.property != NONE)
            }
            _ => None,
        })?;
        if !answered {
            return Ok(None);
        }
        self.take().map(Some)
    }

    fn convert(&self, format: Atom) -> Result<Option<Vec<u8>>, DesktopError> {
        let found = self.ask(format)?;
        Ok(found.map(|found| Arc::unwrap_or_clone(found.bytes)))
    }

    fn ask(&self, name: Atom) -> Result<Option<Format>, DesktopError> {
        let Some(first) = self.answer(name)? else {
            return Ok(None);
        };
        let format = |reply: &GetPropertyReply, bytes| Format {
            name,
            kind: reply.type_,
            unit: reply.format.max(8),
            bytes: Arc::new(bytes),
        };
        if first.type_ != self.incremental {
            let bytes = first.value.clone();
            return Ok(Some(format(&first, bytes)));
        }

        // Large contents arrive in parts. Deleting each part, as `take` does,
        // asks for the next, and an empty part is the end.
        let mut contents = Vec::new();
        loop {
            self.wait(|event| match event {
                Event::PropertyNotify(event)
                    if event.atom == self.landing && event.state == Property::NEW_VALUE =>
                {
                    Some(())
                }
                _ => None,
            })?;
            let part = self.take()?;
            if part.type_ == NONE {
                continue;
            }
            if part.value.is_empty() {
                return Ok(Some(format(&part, contents)));
            }
            if contents.len() + part.value.len() > MAX_BYTES {
                return Err(DesktopError::ClipboardTooLarge);
            }
            contents.extend(part.value);
        }
    }

    fn take(&self) -> Result<GetPropertyReply, DesktopError> {
        let get = || -> Result<GetPropertyReply, XError> {
            let words = u32::try_from(MAX_BYTES / 4).unwrap_or(u32::MAX);
            let any = AtomEnum::ANY;
            let request =
                self.connection
                    .get_property(true, self.window, self.landing, any, 0, words)?;
            Ok(request.reply()?)
        };
        let reply = get()?;
        if reply.bytes_after > 0 {
            return Err(DesktopError::ClipboardTooLarge);
        }
        Ok(reply)
    }

    fn wait<T>(&self, wanted: impl Fn(&Event) -> Option<T>) -> Result<T, DesktopError> {
        let deadline = Instant::now() + self.patience;
        loop {
            while let Some(event) = self
                .connection
                .poll_for_event()
                .map_err(|error| DesktopError::Clipboard(error.to_string()))?
            {
                if let Some(found) = wanted(&event) {
                    return Ok(found);
                }
            }
            if Instant::now() >= deadline {
                return Err(DesktopError::ClipboardTimeout);
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newer_one_wins_also_when_the_clock_begins_again() {
        assert!(is_newer(Some(20), Some(10)));
        assert!(!is_newer(Some(10), Some(20)));
        assert!(!is_newer(Some(10), Some(10)));
        assert!(is_newer(Some(5), Some(u32::MAX - 5)));
        assert!(!is_newer(Some(u32::MAX - 5), Some(5)));
        // What does not say when it was copied counts as old.
        assert!(is_newer(Some(1), None));
        assert!(!is_newer(None, Some(1)));
        assert!(!is_newer(None, None));
    }
}
