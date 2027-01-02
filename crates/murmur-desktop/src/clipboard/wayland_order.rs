//! Whether something was marked or copied last on Wayland, which tells no times. So the
//! desktop part of murmur watches, and writes it into a small file for `murmur copy`. What
//! was copied is never read.
//!
//! The rule: marked text counts only if a watching murmur saw it change after the last copy.
//! If nobody watched, what was copied counts.

use std::{
    fs::{File, OpenOptions, TryLockError},
    io::{Read, Seek, Write},
    path::PathBuf,
};

use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    backend::ObjectId,
    delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self as device, EVT_DATA_OFFER_OPCODE, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::{self as offer, ZwlrDataControlOfferV1},
};

use super::wayland_pass::MARK;
use crate::DesktopError;

fn failed(error: impl std::fmt::Display) -> DesktopError {
    DesktopError::Clipboard(error.to_string())
}

/// What the watcher saw.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Order {
    pub marked_last: bool,
    /// How many copies there were.
    pub copies: u64,
}

impl Order {
    fn written(self) -> String {
        let last = if self.marked_last { "marked" } else { "copied" };
        format!("{last} {}\n", self.copies)
    }

    fn parse(text: &str) -> Option<Self> {
        // Without the end of the line, it is still being written.
        let (last, copies) = text.strip_suffix('\n')?.split_once(' ')?;
        Some(Self {
            marked_last: last == "marked",
            copies: copies.parse().ok()?,
        })
    }
}

/// Of this desktop and this login only.
fn path() -> Option<PathBuf> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").filter(|folder| !folder.is_empty())?;
    let display = std::env::var_os("WAYLAND_DISPLAY").filter(|name| !name.is_empty())?;
    // The name of a display can be a whole path.
    let display = PathBuf::from(display);
    let display = display.file_name()?.to_string_lossy().into_owned();
    Some(PathBuf::from(folder).join(format!("murmur-order-{display}")))
}

/// `None` if nobody watches now.
pub(super) fn seen() -> Option<Order> {
    let mut file = File::open(path()?).ok()?;
    // The watcher keeps it locked. If it is free, what it says is old.
    let Err(TryLockError::WouldBlock) = file.try_lock_shared() else {
        return None;
    };
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    Order::parse(&text)
}

struct Watcher {
    file: File,
    order: Order,
    /// The newest offer that murmur made for one press of a key. It is no copy of the Human.
    passing: Option<ObjectId>,
    /// The desktop first tells what is there already.
    is_new: bool,
    ended: bool,
}

impl Watcher {
    fn note(&mut self, is_marked: bool) {
        if !self.is_new {
            return;
        }
        self.order.marked_last = is_marked;
        self.order.copies += u64::from(!is_marked);
        self.write();
    }

    fn write(&mut self) {
        let text = self.order.written();
        // In one piece, so that nobody reads half of it. Numbers only grow.
        let _ = self.file.rewind();
        let _ = self.file.write_all(text.as_bytes());
        let _ = self.file.set_len(text.len() as u64);
    }
}

/// Watches until the desktop ends.
pub(super) fn watch() -> Result<(), DesktopError> {
    let path = path().ok_or_else(|| failed("no folder for it"))?;
    let connection = Connection::connect_to_env().map_err(failed)?;
    let (globals, mut queue) = registry_queue_init::<Watcher>(&connection).map_err(failed)?;
    let handle = queue.handle();
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).map_err(failed)?;
    // From version 2 on, it tells what is marked.
    let manager: ZwlrDataControlManagerV1 = globals.bind(&handle, 2..=2, ()).map_err(failed)?;
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    let file = options.open(path).map_err(failed)?;
    file.try_lock().map_err(failed)?;
    file.set_len(0).map_err(failed)?;
    let mut watcher = Watcher {
        file,
        order: Order::default(),
        passing: None,
        is_new: false,
        ended: false,
    };
    watcher.write();
    let _device = manager.get_data_device(&seat, &handle, ());
    queue.roundtrip(&mut watcher).map_err(failed)?;
    watcher.is_new = true;
    while !watcher.ended {
        queue.blocking_dispatch(&mut watcher).map_err(failed)?;
    }
    Ok(())
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for Watcher {
    fn event(
        watcher: &mut Self,
        _: &ZwlrDataControlDeviceV1,
        event: device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            device::Event::Selection { id: Some(offer) } => {
                if watcher.passing != Some(offer.id()) {
                    watcher.note(false);
                }
                offer.destroy();
            }
            device::Event::PrimarySelection { id } => match id {
                Some(offer) => {
                    if watcher.passing != Some(offer.id()) {
                        watcher.note(true);
                    }
                    offer.destroy();
                }
                // Nothing is marked any more, so the last copy counts again.
                None if watcher.order.marked_last => {
                    watcher.order.marked_last = false;
                    watcher.write();
                }
                None => {}
            },
            device::Event::Finished => watcher.ended = true,
            _ => {}
        }
    }

    event_created_child!(Watcher, ZwlrDataControlDeviceV1, [
        EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, ()),
    ]);
}

impl Dispatch<WlRegistry, GlobalListContents> for Watcher {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Watcher: ignore WlSeat);
delegate_noop!(Watcher: ZwlrDataControlManagerV1);

/// An offer first names its formats, and only then becomes what is copied or marked.
impl Dispatch<ZwlrDataControlOfferV1, ()> for Watcher {
    fn event(
        watcher: &mut Self,
        offer: &ZwlrDataControlOfferV1,
        event: offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, offer::Event::Offer { mime_type } if mime_type == MARK) {
            watcher.passing = Some(offer.id());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_changed_last_is_written_and_read() {
        let mut watcher = Watcher {
            file: tempfile::tempfile().unwrap(),
            order: Order::default(),
            passing: None,
            is_new: false,
            ended: false,
        };
        let text = |watcher: &mut Watcher| {
            let mut text = String::new();
            watcher.file.rewind().unwrap();
            watcher.file.read_to_string(&mut text).unwrap();
            text
        };
        // What was there before murmur came is not new.
        watcher.note(true);
        assert_eq!(text(&mut watcher), "");
        watcher.is_new = true;
        for (is_marked, copies) in [(true, 0), (false, 1), (true, 1)] {
            watcher.note(is_marked);
            let order = Order::parse(&text(&mut watcher)).unwrap();
            let marked_last = is_marked;
            assert_eq!(
                order,
                Order {
                    marked_last,
                    copies
                }
            );
        }
        for bad in ["", "marked", "marked 1", "copied x\n"] {
            assert_eq!(Order::parse(bad), None, "{bad}");
        }
    }
}
