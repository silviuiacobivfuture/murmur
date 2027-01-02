//! Something on the clipboard of Wayland for a moment, and then what was there before. Through
//! the protocol of wlroots, which sway, Hyprland, COSMIC and KDE have. It tells when somebody
//! reads, but not who.

use std::{
    fs::File,
    io::Write,
    sync::{Arc, Condvar, Mutex, PoisonError, mpsc},
    thread,
    time::Duration,
};

use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self as device, EVT_DATA_OFFER_OPCODE, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::ZwlrDataControlOfferV1,
    zwlr_data_control_source_v1::{self as source, ZwlrDataControlSourceV1},
};

use super::{Clip, Source, everything, formats, wayland, wayland_order};
use crate::DesktopError;

/// So that the watcher of murmur does not take it for a copy of the Human.
pub(super) const MARK: &str = "application/x-murmur-passing";
/// How long the desktop may take to take it.
const PATIENCE: Duration = Duration::from_secs(5);

type Formats = Vec<(String, Arc<Vec<u8>>)>;

fn failed(error: impl std::fmt::Display) -> DesktopError {
    DesktopError::Clipboard(error.to_string())
}

enum Before {
    Unknown,
    Empty,
    Saved { formats: Formats, is_secret: bool },
}

pub(super) struct Passing {
    and_marked: bool,
    before: Before,
    /// Only what is copied. What was marked is of less use, and its program still shows it.
    offer: Option<Offer>,
    tell: Mutex<Option<mpsc::Sender<()>>>,
}

/// What one connection offers, until something else takes its place.
struct Offer(Arc<(Mutex<bool>, Condvar)>);

impl Offer {
    fn has_ended(&self) -> bool {
        *self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns when it has ended, or after `limit`.
    fn wait(&self, limit: Option<Duration>) {
        let (ended, changed) = &*self.0;
        let ended = ended.lock().unwrap_or_else(PoisonError::into_inner);
        match limit {
            Some(limit) => drop(changed.wait_timeout_while(ended, limit, |ended| !*ended)),
            None => drop(changed.wait_while(ended, |ended| !*ended)),
        }
    }
}

impl Passing {
    /// `None` if the desktop does not have this protocol.
    pub fn new(and_marked: bool) -> Option<Self> {
        Server::begin(Vec::new(), None).ok()?;
        Some(Self {
            and_marked,
            before: Before::Unknown,
            offer: None,
            tell: Mutex::default(),
        })
    }

    pub fn save(&mut self) -> Result<(), DesktopError> {
        let names = wayland::offered(Source::Copied).unwrap_or_else(|| Ok(Vec::new()))?;
        if names.is_empty() {
            self.before = Before::Empty;
            return Ok(());
        }
        let found = everything::of(&names, |name, patience| {
            let bytes = wayland::get_within(name, Source::Copied, patience)?;
            Ok(bytes.map(|bytes| {
                let size = bytes.len();
                ((name.to_owned(), Arc::new(bytes)), size)
            }))
        })?;
        self.before = Before::Saved {
            formats: found.into_iter().filter(|(name, _)| name != MARK).collect(),
            is_secret: formats::is_secret(&names),
        };
        Ok(())
    }

    pub fn reads(&self) -> mpsc::Receiver<()> {
        let (tell, reads) = mpsc::channel();
        *self.tell.lock().unwrap_or_else(PoisonError::into_inner) = Some(tell);
        reads
    }

    pub fn offer(&mut self, clip: Clip) -> Result<(), DesktopError> {
        let all = formats::of(clip).into_iter();
        let all = all.map(|(name, bytes)| (name.to_owned(), bytes)).collect();
        let tell = self.tell.lock().unwrap_or_else(PoisonError::into_inner);
        self.offer = Some(serve(all, self.and_marked, tell.clone())?);
        Ok(())
    }

    /// `seen`: how many copies the watcher had counted after the one that may be replaced.
    pub fn put_back(&mut self, seen: Option<u64>) -> Result<bool, DesktopError> {
        let is_ours = match (seen, &self.offer) {
            (Some(seen), _) => wayland_order::seen().is_some_and(|order| order.copies == seen),
            (None, Some(offer)) => !offer.has_ended(),
            (None, None) => false,
        };
        if !is_ours {
            return Ok(false);
        }
        self.offer = match std::mem::replace(&mut self.before, Before::Unknown) {
            Before::Unknown => return Ok(true),
            Before::Empty => {
                Server::begin(Vec::new(), None)?.clear()?;
                None
            }
            Before::Saved { formats, .. } => Some(serve(formats, false, None)?),
        };
        Ok(true)
    }

    pub fn is_secret(&self) -> bool {
        matches!(self.before, Before::Saved { is_secret, .. } if is_secret)
    }

    /// The desktop takes it away when this program ends.
    pub fn wait(&self, limit: Option<Duration>) {
        if let Some(offer) = &self.offer {
            offer.wait(limit);
        }
    }
}

/// Offers this from a thread of its own.
fn serve(
    formats: Formats,
    and_marked: bool,
    tell: Option<mpsc::Sender<()>>,
) -> Result<Offer, DesktopError> {
    let (send, receive) = mpsc::channel();
    let ended = Arc::<(Mutex<bool>, Condvar)>::default();
    let at_end = ended.clone();
    thread::Builder::new()
        .name("clipboard".into())
        .spawn(move || {
            let begun = Server::begin(formats, tell).and_then(|mut server| {
                server.offer(and_marked)?;
                Ok(server)
            });
            match begun {
                Ok(server) => {
                    let _ = send.send(Ok(()));
                    server.run();
                }
                Err(error) => drop(send.send(Err(error))),
            }
            *at_end.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
            at_end.1.notify_all();
        })
        .map_err(failed)?;
    let begun = receive.recv_timeout(PATIENCE);
    begun.unwrap_or(Err(DesktopError::ClipboardTimeout))?;
    Ok(Offer(ended))
}

struct Server {
    queue: EventQueue<Serving>,
    manager: ZwlrDataControlManagerV1,
    device: ZwlrDataControlDeviceV1,
    serving: Serving,
}

struct Serving {
    formats: Formats,
    tell: Option<mpsc::Sender<()>>,
    copied: Option<ZwlrDataControlSourceV1>,
    ended: bool,
}

impl Server {
    fn begin(formats: Formats, tell: Option<mpsc::Sender<()>>) -> Result<Self, DesktopError> {
        let connection = Connection::connect_to_env().map_err(failed)?;
        let (globals, queue) = registry_queue_init::<Serving>(&connection).map_err(failed)?;
        let handle = queue.handle();
        let seat: WlSeat = globals.bind(&handle, 1..=1, ()).map_err(failed)?;
        // From version 2 on, it has what is marked.
        let manager: ZwlrDataControlManagerV1 = globals.bind(&handle, 2..=2, ()).map_err(failed)?;
        let device = manager.get_data_device(&seat, &handle, ());
        let serving = Serving {
            formats,
            tell,
            copied: None,
            ended: false,
        };
        Ok(Self {
            queue,
            manager,
            device,
            serving,
        })
    }

    fn source(&self) -> ZwlrDataControlSourceV1 {
        let source = self.manager.create_data_source(&self.queue.handle(), ());
        for (name, _) in &self.serving.formats {
            source.offer(name.clone());
        }
        source.offer(MARK.into());
        source
    }

    fn offer(&mut self, and_marked: bool) -> Result<(), DesktopError> {
        let source = self.source();
        self.device.set_selection(Some(&source));
        self.serving.copied = Some(source);
        if and_marked {
            self.device.set_primary_selection(Some(&self.source()));
        }
        self.settle()
    }

    fn clear(mut self) -> Result<(), DesktopError> {
        self.device.set_selection(None);
        self.settle()
    }

    fn settle(&mut self) -> Result<(), DesktopError> {
        let done = self.queue.roundtrip(&mut self.serving);
        done.map(|_| ()).map_err(failed)
    }

    /// Until something else was copied, or the desktop ends.
    fn run(mut self) {
        while !self.serving.ended && self.queue.blocking_dispatch(&mut self.serving).is_ok() {}
    }
}

impl Dispatch<ZwlrDataControlSourceV1, ()> for Serving {
    fn event(
        serving: &mut Self,
        source: &ZwlrDataControlSourceV1,
        event: source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            source::Event::Send { mime_type, fd } => {
                let mut all = serving.formats.iter();
                let found = all.find(|(name, _)| *name == mime_type);
                let Some((_, bytes)) = found else {
                    return;
                };
                let (bytes, tell) = (bytes.clone(), serving.tell.clone());
                // A slow reader must not hold up the others.
                thread::spawn(move || {
                    let _ = File::from(fd).write_all(&bytes);
                    if let Some(tell) = tell {
                        let _ = tell.send(());
                    }
                });
            }
            source::Event::Cancelled => {
                serving.ended |= serving.copied.as_ref() == Some(source);
                source.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for Serving {
    fn event(
        serving: &mut Self,
        _: &ZwlrDataControlDeviceV1,
        event: device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            device::Event::Selection { id: Some(offer) }
            | device::Event::PrimarySelection { id: Some(offer) } => offer.destroy(),
            device::Event::Finished => serving.ended = true,
            _ => {}
        }
    }

    event_created_child!(Serving, ZwlrDataControlDeviceV1, [
        EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, ()),
    ]);
}

impl Dispatch<WlRegistry, GlobalListContents> for Serving {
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

delegate_noop!(Serving: ignore WlSeat);
delegate_noop!(Serving: ZwlrDataControlManagerV1);
delegate_noop!(Serving: ignore ZwlrDataControlOfferV1);
