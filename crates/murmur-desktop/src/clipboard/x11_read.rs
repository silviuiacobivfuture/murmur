//! Reading the clipboard from whichever X11 program owns it.

use std::{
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

use super::{Clip, Content, MAX_BYTES, uri};
use crate::{
    DesktopError,
    x11::{self, XError},
};

/// How long the owner may stay silent, also between parts of large contents.
const PATIENCE: Duration = Duration::from_secs(2);

/// Set by KeePassXC, KWallet and others on contents they consider secret.
pub(super) const SECRET_HINT: &str = "x-kde-passwordManagerHint";

pub(super) const URI_LIST: &str = "text/uri-list";
pub(super) const GNOME_FILES: &str = "x-special/gnome-copied-files";
pub(super) const PNG: &str = "image/png";
const FILES: [&str; 2] = [URI_LIST, GNOME_FILES];
/// Best first. `STRING` is Latin-1, the others are read as UTF-8.
const TEXTS: [&str; 5] = [
    "UTF8_STRING",
    "text/plain;charset=utf-8",
    "text/plain;charset=UTF-8",
    "text/plain",
    "STRING",
];

impl From<XError> for DesktopError {
    fn from(error: XError) -> Self {
        Self::Clipboard(error.0)
    }
}

pub(super) fn read(display: Option<&str>) -> Result<Clip, DesktopError> {
    let reader = Reader::new(display)?;
    let formats = reader.formats()?;
    let sensitive = formats.iter().any(|name| name == SECRET_HINT);
    let offered = |wanted: &[&'static str]| -> Vec<&'static str> {
        let has = |name: &&'static str| formats.iter().any(|format| format == name);
        wanted.iter().copied().filter(has).collect()
    };
    let content = if let Some(files) = reader.files(&offered(&FILES))? {
        Content::Files(files)
    } else if let Some(text) = reader.text(&offered(&TEXTS))? {
        Content::Text(text)
    } else if let Some(png) = reader.image(&offered(&[PNG]))? {
        Content::Image(png)
    } else if formats.is_empty() || !offered(&TEXTS).is_empty() {
        return Err(DesktopError::ClipboardEmpty);
    } else {
        // Upper-case names are X11 internals that would only confuse.
        let mut readable: Vec<_> = formats
            .iter()
            .filter(|name| name.contains('/'))
            .map(|name| crate::text::one_line(name, 60))
            .collect();
        readable.truncate(5);
        return Err(DesktopError::ClipboardUnsupported(readable));
    };
    Ok(Clip { content, sensitive })
}

struct Reader {
    connection: RustConnection,
    window: Window,
    clipboard: Atom,
    /// Where the owner puts its answer.
    landing: Atom,
    incremental: Atom,
}

impl Reader {
    fn new(display: Option<&str>) -> Result<Self, DesktopError> {
        let (connection, root) = x11::connect(display)?;
        Ok(Self::on(connection, root)?)
    }

    fn on(connection: RustConnection, root: Window) -> Result<Self, XError> {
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
            clipboard: x11::atom(&connection, "CLIPBOARD")?,
            landing: x11::atom(&connection, "MURMUR_CLIPBOARD")?,
            incremental: x11::atom(&connection, "INCR")?,
            connection,
            window,
        })
    }

    /// The names of all formats on offer. Empty if the clipboard is.
    fn formats(&self) -> Result<Vec<String>, DesktopError> {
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

    fn files(&self, formats: &[&str]) -> Result<Option<Vec<std::path::PathBuf>>, DesktopError> {
        for format in formats {
            let files = self.get(format)?.map(|list| uri::decode(&list));
            if let Some(files) = files.filter(|files| !files.is_empty()) {
                return Ok(Some(files));
            }
        }
        Ok(None)
    }

    fn text(&self, formats: &[&str]) -> Result<Option<String>, DesktopError> {
        for format in formats {
            let Some(bytes) = self.get(format)?.filter(|bytes| !bytes.is_empty()) else {
                continue;
            };
            return Ok(Some(if *format == "STRING" {
                bytes.into_iter().map(char::from).collect()
            } else {
                String::from_utf8(bytes)
                    .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
            }));
        }
        Ok(None)
    }

    fn image(&self, formats: &[&str]) -> Result<Option<Vec<u8>>, DesktopError> {
        for format in formats {
            let png = self.get(format)?;
            if let Some(png) = png.filter(|png| png.starts_with(b"\x89PNG\r\n\x1a\n")) {
                return Ok(Some(png));
            }
        }
        Ok(None)
    }

    fn get(&self, format: &str) -> Result<Option<Vec<u8>>, DesktopError> {
        let format = x11::atom(&self.connection, format).map_err(XError::from)?;
        self.convert(format)
    }

    /// Asks the owner for one format. `None` if it has nothing to give.
    fn convert(&self, format: Atom) -> Result<Option<Vec<u8>>, DesktopError> {
        let ask = || -> Result<(), XError> {
            self.connection.convert_selection(
                self.window,
                self.clipboard,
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
        let first = self.take()?;
        if first.type_ != self.incremental {
            return Ok(Some(first.value));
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
                return Ok(Some(contents));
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
        let deadline = Instant::now() + PATIENCE;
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
