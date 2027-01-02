//! All formats on the clipboard of Windows, to put them back later just as they were.

use clipboard_win::{
    Clipboard, formats,
    raw::{self, EnumFormats},
};

use super::everything;
use crate::DesktopError;

/// Another program may have the clipboard open in this moment.
const TRIES: usize = 20;
/// Of OLE, with the numbers of windows and objects in the program that copied.
const OF_OLE: [&str; 2] = ["DataObject", "Ole Private Data"];
/// Neither the history of Windows, the cloud nor other programs keep what murmur puts back.
const UNRECORDED: [&str; 3] = [
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
    "Clipboard Viewer Ignore",
];

/// In the order in which the program offered them.
pub(super) struct Kept(Vec<(u32, Vec<u8>)>);

fn failed(error: impl std::fmt::Display) -> DesktopError {
    DesktopError::Clipboard(error.to_string())
}

/// Whether it is a piece of memory. Others are numbers of things that belong to a program.
fn has_bytes(format: u32) -> bool {
    let is_thing = matches!(
        format,
        formats::CF_BITMAP
            | formats::CF_METAFILEPICT
            | formats::CF_PALETTE
            | formats::CF_ENHMETAFILE
    );
    // For its owner only, private, and things of GDI.
    !is_thing && !(0x80..=0x8F).contains(&format) && !(0x200..=0x3FF).contains(&format)
}

pub(super) fn keep() -> Result<Kept, DesktopError> {
    let _open = Clipboard::new_attempts(TRIES).map_err(failed)?;
    let mut all: Vec<_> = EnumFormats::new()
        .filter(|format| has_bytes(*format))
        .filter(|format| {
            let name = raw::format_name_big(*format);
            !name.is_some_and(|name| OF_OLE.contains(&name.as_str()))
        })
        .collect();
    // Windows makes each of the two from the other, and lists that one last.
    let pictures = [formats::CF_DIB, formats::CF_DIBV5];
    let first = all.iter().copied().find(|it| pictures.contains(it));
    all.retain(|it| !pictures.contains(it) || Some(*it) == first);
    let names: Vec<_> = all.iter().map(ToString::to_string).collect();
    everything::of(&names, |name, _| {
        let Ok(format) = name.parse() else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        // It can offer more than it has, such as the contents of a file that it makes later.
        let found = raw::get_vec(format, &mut bytes).is_ok();
        let size = bytes.len();
        Ok(found.then_some(((format, bytes), size)))
    })
    .map(Kept)
}

pub(super) fn put(kept: &Kept) -> Result<(), DesktopError> {
    let _open = Clipboard::new_attempts(TRIES).map_err(failed)?;
    raw::empty().map_err(failed)?;
    if kept.0.is_empty() {
        return Ok(());
    }
    for (format, bytes) in &kept.0 {
        // Nothing can be stored of an empty one.
        if !bytes.is_empty() {
            raw::set_without_clear(*format, bytes).map_err(failed)?;
        }
    }
    for name in UNRECORDED {
        if let Some(format) = raw::register_format(name) {
            // At worst, a list of old copies has it twice.
            let _ = raw::set_without_clear(format.get(), &0_u32.to_ne_bytes());
        }
    }
    Ok(())
}
