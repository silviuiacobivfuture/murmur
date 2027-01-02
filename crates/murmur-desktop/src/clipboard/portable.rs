//! macOS and Windows, where the system stores the clipboard.

use std::io::Cursor;
#[cfg(not(target_os = "linux"))]
use std::{sync::mpsc::Receiver, time::Duration};

use arboard::{Error, ImageData};

use super::{Clip, Content, MAX_BYTES};
use crate::DesktopError;

impl From<Error> for DesktopError {
    fn from(error: Error) -> Self {
        match error {
            Error::ContentNotAvailable => Self::ClipboardEmpty,
            other => Self::Clipboard(other.to_string()),
        }
    }
}

pub(super) struct Owner {
    clipboard: arboard::Clipboard,
}

impl Owner {
    pub fn new(_display: Option<&str>) -> Result<Self, DesktopError> {
        let clipboard = arboard::Clipboard::new()?;
        Ok(Self { clipboard })
    }

    pub fn write(&mut self, clip: Clip) -> Result<(), DesktopError> {
        // arboard only adds files there. Beside what an older program left, the Explorer does
        // not see them, and others paste the old text as well.
        if cfg!(windows) && matches!(clip.content, Content::Files(_)) {
            self.clipboard.clear()?;
        }
        let set = self.clipboard.set();
        #[cfg(target_os = "macos")]
        let set = match clip.sensitive {
            true => arboard::SetExtApple::exclude_from_history(set),
            false => set,
        };
        #[cfg(windows)]
        let set = match clip.sensitive {
            true => arboard::SetExtWindows::exclude_from_history(
                arboard::SetExtWindows::exclude_from_cloud(
                    arboard::SetExtWindows::exclude_from_monitoring(set),
                ),
            ),
            false => set,
        };
        match clip.content {
            Content::Text(text) => set.text(stored(text, cfg!(windows)))?,
            Content::Image(png) => set.image(from_png(&png)?)?,
            Content::Files(files) => set.file_list(&files)?,
            // One of the two is all that can be set here. Files can be saved in another way.
            Content::Both { text, .. } => set.text(stored(text, cfg!(windows)))?,
        }
        Ok(())
    }

    /// The system already has the contents.
    pub fn wait(&self) {}
}

/// Something on the clipboard for a moment, and then what was there before. Neither system
/// says when a program reads it.
#[cfg(not(target_os = "linux"))]
pub(super) struct Passing {
    owner: Owner,
    before: Option<super::raw::Kept>,
    is_secret: bool,
    /// The clipboard after the last change that was made here.
    ours: Option<u64>,
}

#[cfg(not(target_os = "linux"))]
impl Passing {
    pub fn new(display: Option<&str>, _and_marked: bool) -> Result<Self, DesktopError> {
        Ok(Self {
            owner: Owner::new(display)?,
            before: None,
            is_secret: false,
            ours: None,
        })
    }

    pub fn save(&mut self) -> Result<bool, DesktopError> {
        self.is_secret = is_sensitive();
        self.before = Some(super::raw::keep()?);
        Ok(true)
    }

    pub fn reads(&self, _by: Option<u64>) -> Option<Receiver<()>> {
        None
    }

    pub fn offer(&mut self, clip: Clip) -> Result<(), DesktopError> {
        let written = self.owner.write(clip);
        // Also if it failed, since the old contents can be gone by then.
        self.ours = stamp();
        written
    }

    /// The system keeps it from then on, also when this program ends.
    pub fn put_back(&mut self, seen: Option<u64>) -> Result<bool, DesktopError> {
        let expected = seen.or(self.ours);
        if expected.is_none() || stamp() != expected {
            return Ok(false);
        }
        if let Some(before) = self.before.take() {
            super::raw::put(&before)?;
            self.ours = stamp();
        }
        Ok(true)
    }

    pub fn is_secret(&self) -> bool {
        self.is_secret
    }

    /// Without a limit there is nothing to wait for.
    pub fn wait(&self, limit: Option<Duration>) {
        let Some(limit) = limit else {
            return;
        };
        std::thread::sleep(limit);
        if stamp() == self.ours
            && let Ok(mut clipboard) = arboard::Clipboard::new()
        {
            let _ = clipboard.clear();
        }
    }
}

pub(super) fn read() -> Result<Clip, DesktopError> {
    let mut clipboard = arboard::Clipboard::new()?;
    let content = read_content(&mut clipboard)?;
    Ok(Clip {
        content,
        sensitive: is_sensitive(),
    })
}

#[cfg(target_os = "macos")]
pub(super) fn stamp() -> Option<u64> {
    let count = objc2_app_kit::NSPasteboard::generalPasteboard().changeCount();
    u64::try_from(count).ok()
}

#[cfg(windows)]
pub(super) fn stamp() -> Option<u64> {
    clipboard_win::raw::seq_num().map(|number| number.get().into())
}

/// On Windows a line ends with two characters, and on all others with one. Between machines
/// it is always one, or a terminal on Linux would take each line twice.
fn shared(text: String, is_windows: bool) -> String {
    match is_windows {
        true => text.replace("\r\n", "\n"),
        false => text,
    }
}

/// As programs expect it on the clipboard of this system.
fn stored(text: String, is_windows: bool) -> String {
    match is_windows {
        true => shared(text, true).replace('\n', "\r\n"),
        false => text,
    }
}

fn read_content(clipboard: &mut arboard::Clipboard) -> Result<Content, DesktopError> {
    match clipboard.get().file_list() {
        Ok(files) if !files.is_empty() => return Ok(Content::Files(files)),
        Ok(_) | Err(Error::ContentNotAvailable) => {}
        // The text beside the files is only their names, which nobody wants in their place.
        Err(error) => return Err(error.into()),
    }
    match clipboard.get_text() {
        Ok(text) if text.len() > MAX_BYTES => return Err(DesktopError::ClipboardTooLarge),
        Ok(text) if !text.is_empty() => {
            return Ok(Content::Text(shared(text, cfg!(windows))));
        }
        _ => {}
    }
    to_png(&clipboard.get_image()?).map(Content::Image)
}

#[cfg(target_os = "macos")]
fn is_sensitive() -> bool {
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::NSString;

    // Agreed between password managers, see nspasteboard.org.
    let marks = [
        "org.nspasteboard.ConcealedType",
        "com.agilebits.onepassword",
    ];
    NSPasteboard::generalPasteboard()
        .types()
        .is_some_and(|types| {
            marks
                .iter()
                .any(|mark| types.containsObject(&NSString::from_str(mark)))
        })
}

#[cfg(windows)]
fn is_sensitive() -> bool {
    use clipboard_win::{is_format_avail, register_format};

    ["ExcludeClipboardContentFromMonitorProcessing"]
        .iter()
        .filter_map(|name| register_format(name))
        .any(|format| is_format_avail(format.get()))
}

#[cfg(not(any(target_os = "macos", windows)))]
fn is_sensitive() -> bool {
    false
}

fn to_png(image: &ImageData<'_>) -> Result<Vec<u8>, DesktopError> {
    let failed = |error: png::EncodingError| DesktopError::Clipboard(error.to_string());
    let size = |length: usize| u32::try_from(length).map_err(|_| DesktopError::ClipboardTooLarge);
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, size(image.width)?, size(image.height)?);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(&image.bytes).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(file)
}

fn from_png(file: &[u8]) -> Result<ImageData<'static>, DesktopError> {
    let failed = |error: png::DecodingError| DesktopError::Clipboard(error.to_string());
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(file),
        png::Limits {
            bytes: MAX_BYTES * 4,
        },
    );
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(failed)?;
    // The image comes from another machine and may claim any size.
    let size = reader
        .output_buffer_size()
        .filter(|size| *size <= MAX_BYTES * 4)
        .ok_or(DesktopError::ClipboardTooLarge)?;
    let mut pixels = vec![0; size];
    let info = reader.next_frame(&mut pixels).map_err(failed)?;
    pixels.truncate(info.buffer_size());
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::Rgb => pixels
            .as_chunks()
            .0
            .iter()
            .flat_map(|[r, g, b]| [*r, *g, *b, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => pixels
            .as_chunks()
            .0
            .iter()
            .flat_map(|[grey, a]| [*grey, *grey, *grey, *a])
            .collect(),
        _ => pixels.iter().flat_map(|p| [*p, *p, *p, 255]).collect(),
    };
    Ok(ImageData {
        width: info.width as usize,
        height: info.height as usize,
        bytes: rgba.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_end_as_on_the_system_where_they_are_pasted() {
        let systems = [("Linux", false), ("macOS", false), ("Windows", true)];
        for (from, from_windows) in systems {
            for (to, to_windows) in systems {
                let end = |is_windows| if is_windows { "\r\n" } else { "\n" };
                let text = |end| ["one", "  two 🐎", "", "žluťoučký"].join(end);
                let sent = shared(text(end(from_windows)), from_windows);
                assert_eq!(sent, text("\n"), "from {from}");
                let pasted = stored(sent, to_windows);
                assert_eq!(pasted, text(end(to_windows)), "{from} to {to}");
            }
        }
        // Lines that end in both ways do not get a third one.
        assert_eq!(stored("a\r\nb\nc".into(), true), "a\r\nb\r\nc");
    }

    #[test]
    fn images_survive_conversion() {
        let image = ImageData {
            width: 2,
            height: 1,
            bytes: vec![1, 2, 3, 4, 250, 251, 252, 255].into(),
        };
        let file = to_png(&image).unwrap();
        let back = from_png(&file).unwrap();
        assert_eq!((back.width, back.height), (2, 1));
        assert_eq!(back.bytes, image.bytes);
    }

    #[test]
    fn grey_images_become_rgba() {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 2, 1);
        encoder.set_color(png::ColorType::Grayscale);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[7, 9])
            .unwrap();
        let image = from_png(&file).unwrap();
        assert_eq!(*image.bytes, [7, 7, 7, 255, 9, 9, 9, 255]);
    }

    #[test]
    fn damaged_images_are_reported() {
        assert!(from_png(b"\x89PNG\r\n\x1a\nnonsense").is_err());
    }
}
