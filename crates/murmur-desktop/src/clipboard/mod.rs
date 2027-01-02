//! Reading and writing the system clipboard.
//!
//! On Linux the clipboard has no storage: the program that copied something must
//! stay alive to hand it out. [`Clipboard`] does that from a background thread
//! for as long as it exists, so the daemon should keep one. A short-lived
//! process must instead leave a helper behind that calls [`hold`], which
//! returns once something else is copied. macOS and Windows store the contents
//! themselves.

use std::path::PathBuf;

use crate::DesktopError;

#[cfg(target_os = "linux")]
mod formats;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod uri;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod wayland_order;
#[cfg(target_os = "linux")]
mod x11_read;
#[cfg(target_os = "linux")]
mod x11_times;
#[cfg(target_os = "linux")]
mod x11_write;

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "linux")]
pub use linux::watch;

// Also built for tests on Linux, where it is checked but never touches a
// clipboard.
#[cfg(any(not(target_os = "linux"), test))]
#[cfg_attr(target_os = "linux", allow(dead_code))]
mod portable;
#[cfg(not(target_os = "linux"))]
use portable as platform;

/// Largest contents that are read.
pub const MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq)]
pub enum Content {
    Text(String),
    /// An image as a PNG file.
    Image(Vec<u8>),
    /// Copied files, as absolute paths. They may no longer exist.
    Files(Vec<PathBuf>),
    /// Only to write. Each program takes what it can use.
    Both {
        text: String,
        files: Vec<PathBuf>,
    },
}

/// Contents are private, so only their kind and size are shown.
impl std::fmt::Debug for Content {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(text) => write!(f, "Text({} bytes)", text.len()),
            Self::Image(png) => write!(f, "Image({} bytes)", png.len()),
            Self::Files(files) => write!(f, "Files({})", files.len()),
            Self::Both { text, files } => {
                write!(f, "Both({} bytes, {})", text.len(), files.len())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub content: Content,
    /// A password manager marked it as secret. Ask before sending it.
    pub sensitive: bool,
}

/// Where something came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// On Linux, text that is only marked can be read.
    Marked,
    Copied,
}

/// How the clipboard is read here, and the names of the formats that the other program
/// offers. For the log: it says why a copied file was not seen as one. Empty if unknown.
pub fn offered(display: Option<&str>, source: Source) -> (&'static str, Vec<String>) {
    #[cfg(target_os = "linux")]
    return linux::offered(display, source);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (display, source);
        ("", Vec::new())
    }
}

/// Reads the clipboard: files if there are any, else text, else an image.
/// `display` selects an X display and is ignored elsewhere; `None` uses the
/// desktop's own one.
pub fn read(display: Option<&str>) -> Result<Clip, DesktopError> {
    #[cfg(target_os = "linux")]
    return linux::read(display);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = display;
        portable::read()
    }
}

/// As [`read`], but text that was marked after the last copy comes first.
pub fn latest(display: Option<&str>) -> Result<(Clip, Source), DesktopError> {
    #[cfg(target_os = "linux")]
    return linux::latest(display);
    #[cfg(not(target_os = "linux"))]
    read(display).map(|clip| (clip, Source::Copied))
}

/// Changes with each copy. `None` if nobody can tell.
pub fn stamp(display: Option<&str>) -> Option<u64> {
    #[cfg(target_os = "linux")]
    return linux::stamp(display);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = display;
        portable::stamp()
    }
}

/// Writes the clipboard and keeps the contents available.
pub struct Clipboard {
    inner: platform::Owner,
}

impl Clipboard {
    pub fn new(display: Option<&str>) -> Result<Self, DesktopError> {
        platform::Owner::new(display).map(|inner| Self { inner })
    }

    /// Replaces the clipboard. Sensitive contents are marked so that clipboard
    /// managers do not record them.
    pub fn write(&mut self, clip: Clip) -> Result<(), DesktopError> {
        if let Content::Files(files) | Content::Both { files, .. } = &clip.content
            && (files.is_empty() || files.iter().any(|file| !file.is_absolute()))
        {
            return Err(DesktopError::Clipboard(
                "copied files need absolute paths".into(),
            ));
        }
        self.inner.write(clip)
    }

    /// The next contents take the place of what is marked as well. Old terminals paste that.
    pub fn also_marked(&mut self) {
        #[cfg(target_os = "linux")]
        self.inner.also_marked();
    }

    /// Gets something each time that a program reads the contents. `None` if nobody can tell.
    pub fn reads(&mut self) -> Option<std::sync::mpsc::Receiver<()>> {
        #[cfg(target_os = "linux")]
        return self.inner.reads();
        #[cfg(not(target_os = "linux"))]
        None
    }

    /// Waits until something else has been copied.
    pub fn wait(&self) {
        self.inner.wait();
    }
}

/// Writes the clipboard and returns when the contents are no longer needed.
pub fn hold(display: Option<&str>, clip: Clip) -> Result<(), DesktopError> {
    let mut clipboard = Clipboard::new(display)?;
    clipboard.write(clip)?;
    clipboard.wait();
    Ok(())
}
