//! The clipboard on Wayland, through the protocol that KDE, COSMIC, Hyprland,
//! sway and others offer to programs without a window. GNOME has none; there,
//! programs for X11 share the clipboard with all others, so that way is used.

use std::{
    io::Read,
    sync::{Arc, Condvar, Mutex, PoisonError, mpsc},
    thread,
    time::Duration,
};

use wl_clipboard_rs::{
    copy::{self, MimeSource, Options, Source},
    paste::{self, ClipboardType, Error, MimeType, Seat},
};

use super::{Clip, MAX_BYTES, Source as From, formats};
use crate::DesktopError;

/// How long a program may take to hand over what it offers.
const PATIENCE: Duration = Duration::from_secs(10);

fn failed(error: impl std::fmt::Display) -> DesktopError {
    DesktopError::Clipboard(error.to_string())
}

fn place(source: From) -> ClipboardType {
    match source {
        From::Copied => ClipboardType::Regular,
        From::Marked => ClipboardType::Primary,
    }
}

/// What is on offer. `None` if the clipboard cannot be used in this way.
pub(super) fn offered(source: From) -> Option<Result<Vec<String>, DesktopError>> {
    std::env::var_os("WAYLAND_DISPLAY").filter(|name| !name.is_empty())?;
    match paste::get_mime_types(place(source), Seat::Unspecified) {
        Ok(formats) => Some(Ok(formats.into_iter().collect())),
        Err(Error::ClipboardEmpty | Error::NoMimeType) => Some(Ok(Vec::new())),
        Err(
            Error::MissingProtocol { .. }
            | Error::SocketOpenError(_)
            | Error::WaylandConnection(_)
            | Error::NoSeats
            | Error::PrimarySelectionUnsupported,
        ) => None,
        Err(error) => Some(Err(failed(error))),
    }
}

pub(super) fn is_possible() -> bool {
    offered(From::Copied).is_some()
}

/// `None` if the clipboard cannot be used in this way.
pub(super) fn read(source: From) -> Option<Result<Clip, DesktopError>> {
    let formats = match offered(source)? {
        Ok(formats) => formats,
        Err(error) => return Some(Err(error)),
    };
    Some(formats::choose(&formats, |format| get(format, source)))
}

fn get(format: &str, source: From) -> Result<Option<Vec<u8>>, DesktopError> {
    get_within(format, source, PATIENCE)
}

pub(super) fn get_within(
    format: &str,
    source: From,
    patience: Duration,
) -> Result<Option<Vec<u8>>, DesktopError> {
    let format = format.to_owned();
    let (send, receive) = mpsc::channel();
    // Reading cannot be interrupted, so a silent program is left behind.
    thread::spawn(move || {
        let _ = send.send(contents(&format, source));
    });
    let read = receive.recv_timeout(patience);
    read.unwrap_or(Err(DesktopError::ClipboardTimeout))
}

fn contents(format: &str, source: From) -> Result<Option<Vec<u8>>, DesktopError> {
    let wanted = MimeType::Specific(format);
    let pipe = match paste::get_contents(place(source), Seat::Unspecified, wanted) {
        Ok((pipe, _)) => pipe,
        // Something else was copied in the meantime.
        Err(Error::ClipboardEmpty | Error::NoMimeType) => return Ok(None),
        Err(error) => return Err(failed(error)),
    };
    let mut bytes = Vec::new();
    let most = MAX_BYTES as u64 + 1;
    pipe.take(most).read_to_end(&mut bytes).map_err(failed)?;
    if bytes.len() > MAX_BYTES {
        return Err(DesktopError::ClipboardTooLarge);
    }
    Ok(Some(bytes))
}

/// Hands out what was copied, on threads of its own.
#[derive(Default)]
pub(super) struct Owner {
    /// How many copies are still on offer. An older one ends by itself.
    offers: Arc<(Mutex<usize>, Condvar)>,
    /// Whether it takes the place of what is marked as well.
    pub also_marked: bool,
}

impl Owner {
    pub fn write(&self, clip: Clip) -> Result<(), DesktopError> {
        let sources = formats::of(clip)
            .into_iter()
            // Those names are of X11.
            .filter(|(name, _)| name.contains('/') || name.contains('-'))
            .map(|(name, bytes)| MimeSource {
                source: Source::Bytes(bytes.as_slice().into()),
                mime_type: copy::MimeType::Specific(name.into()),
            })
            .collect();
        let (send, receive) = mpsc::channel();
        let offers = self.offers.clone();
        let place = match self.also_marked {
            true => copy::ClipboardType::Both,
            false => copy::ClipboardType::Regular,
        };
        thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || {
                let mut options = Options::new();
                options.foreground(true).clipboard(place);
                options.omit_additional_text_mime_types(true);
                match options.prepare_copy_multi(sources) {
                    Ok(prepared) => {
                        *offers.0.lock().unwrap_or_else(PoisonError::into_inner) += 1;
                        let _ = send.send(Ok(()));
                        let _ = prepared.serve();
                        *offers.0.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
                        offers.1.notify_all();
                    }
                    Err(error) => {
                        let _ = send.send(Err(failed(error)));
                    }
                }
            })
            .map_err(failed)?;
        let written = receive.recv_timeout(PATIENCE);
        written.unwrap_or(Err(DesktopError::ClipboardTimeout))
    }

    pub fn wait(&self) {
        let (count, changed) = &*self.offers;
        let mut count = count.lock().unwrap_or_else(PoisonError::into_inner);
        while *count > 0 {
            count = changed.wait(count).unwrap_or_else(PoisonError::into_inner);
        }
    }
}
