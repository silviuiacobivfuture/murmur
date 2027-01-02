//! All items on the clipboard of macOS, to put them back later just as they were.

use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSData, NSString};

use super::everything;
use crate::DesktopError;

/// Programs that list old copies leave out what has this, see nspasteboard.org.
const PASSING: &str = "org.nspasteboard.TransientType";

/// Each item with its formats.
pub(super) struct Kept(Vec<Vec<(String, Vec<u8>)>>);

pub(super) fn keep() -> Result<Kept, DesktopError> {
    let items = NSPasteboard::generalPasteboard().pasteboardItems();
    let items: Vec<_> = items.iter().flat_map(|items| items.to_vec()).collect();
    // All of them together may have only so much.
    let mut names = Vec::new();
    for (at, item) in items.iter().enumerate() {
        let types = item.types().to_vec();
        names.extend(types.iter().map(|name| format!("{at} {name}")));
    }
    let found = everything::of(&names, |name, _| {
        let Some((at, name)) = name.split_once(' ') else {
            return Ok(None);
        };
        let item = at
            .parse()
            .ok()
            .and_then(|at: usize| Some((at, items.get(at)?)));
        let bytes = item.and_then(|(at, item)| {
            let data = item.dataForType(&NSString::from_str(name))?;
            Some((at, data.to_vec()))
        });
        Ok(bytes.map(|(at, bytes)| {
            let size = bytes.len();
            ((at, name.to_owned(), bytes), size)
        }))
    })?;
    let mut kept: Vec<Vec<_>> = items.iter().map(|_| Vec::new()).collect();
    for (at, name, bytes) in found {
        kept[at].push((name, bytes));
    }
    Ok(Kept(kept))
}

pub(super) fn put(kept: &Kept) -> Result<(), DesktopError> {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    if kept.0.is_empty() {
        return Ok(());
    }
    let items = kept.0.iter().enumerate().map(|(at, formats)| {
        let item = NSPasteboardItem::new();
        for (name, bytes) in formats {
            item.setData_forType(&NSData::with_bytes(bytes), &NSString::from_str(name));
        }
        if at == 0 {
            item.setData_forType(&NSData::with_bytes(&[]), &NSString::from_str(PASSING));
        }
        ProtocolObject::<dyn NSPasteboardWriting>::from_retained(item)
    });
    let items: Vec<_> = items.collect();
    match board.writeObjects(&NSArray::from_retained_slice(&items)) {
        true => Ok(()),
        false => Err(DesktopError::Clipboard("macOS did not take it".into())),
    }
}
