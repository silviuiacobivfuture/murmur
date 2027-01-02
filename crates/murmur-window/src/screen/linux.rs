//! X11, which says where the pointer and the bars are, and Wayland, which says
//! nothing and places windows itself.

use eframe::egui::{Pos2, Rect, pos2, vec2};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use x11rb::{
    connection::Connection,
    properties::{WmSizeHints, WmSizeHintsSpecification},
    protocol::xproto::{
        Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, PropMode, Window as Id,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use super::Screen;
use crate::chrome::Chrome;

struct Display {
    connection: RustConnection,
    root: Id,
    number: usize,
}

impl Display {
    fn open() -> Option<Self> {
        let (connection, number) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(number)?.root;
        Some(Self {
            connection,
            root,
            number,
        })
    }

    fn atom(&self, name: &str) -> Option<Atom> {
        let asked = self.connection.intern_atom(false, name.as_bytes()).ok()?;
        Some(asked.reply().ok()?.atom)
    }

    fn pointer(&self) -> Option<Pos2> {
        let pointer = self
            .connection
            .query_pointer(self.root)
            .ok()?
            .reply()
            .ok()?;
        Some(pos2(f32::from(pointer.root_x), f32::from(pointer.root_y)))
    }

    fn numbers(&self, of: Id, name: &str, count: u32) -> Option<Vec<u32>> {
        let (kind, name) = (AtomEnum::ANY, self.atom(name)?);
        let asked = self
            .connection
            .get_property(false, of, name, kind, 0, count);
        Some(asked.ok()?.reply().ok()?.value32()?.collect())
    }

    fn number_of(&self, window: Id, name: &str) -> Option<u32> {
        self.numbers(window, name, 1)?.first().copied()
    }

    /// Asks the desktop to do something with a window.
    fn request(&self, window: Id, name: &str, data: [u32; 5]) -> Option<()> {
        let message = ClientMessageEvent::new(32, window, self.atom(name)?, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let sent = self.connection.send_event(false, self.root, mask, message);
        sent.ok().map(|_| ())
    }

    /// What bars and docks leave of all screens together.
    fn work_area(&self) -> Option<Rect> {
        let desktop = self.number_of(self.root, "_NET_CURRENT_DESKTOP");
        let areas = self.numbers(self.root, "_NET_WORKAREA", 4 * 64)?;
        let mut areas = areas.as_chunks::<4>().0.iter();
        let [x, y, width, height] = *areas.nth(desktop.unwrap_or(0) as usize)?;
        let corner = pos2(x as i32 as f32, y as i32 as f32);
        Some(Rect::from_min_size(
            corner,
            vec2(width as f32, height as f32),
        ))
    }
}

/// murmur draws all of it. Corners and shadow need transparent windows, which
/// not every desktop has.
pub fn chrome(is_wayland: bool) -> Chrome {
    let manager = || {
        let display = Display::open()?;
        let name = display.atom(&format!("_NET_WM_CM_S{}", display.number))?;
        let owner = display.connection.get_selection_owner(name).ok()?;
        Some(owner.reply().ok()?.owner != x11rb::NONE)
    };
    Chrome::drawn(is_wayland || manager() == Some(true))
}

pub fn current(window: &Window) -> Option<Screen> {
    let display = x11_window(window).and_then(|_| Display::open());
    let pointer = display.as_ref().and_then(Display::pointer);
    let (whole, scale) = super::monitor(window, pointer)?;
    let area = display.as_ref().and_then(Display::work_area);
    let free = area.map_or(whole, |area| area.intersect(whole));
    // Some report nonsense when screens were just changed.
    let is_usable = free.width() > whole.width() / 2.0 && free.height() > whole.height() / 2.0;
    let free = if is_usable { free } else { whole };
    Some(Screen { whole, free, scale })
}

pub fn put(window: &Window, place: Rect) {
    super::put_in_pixels(window, place);
    let ask = || {
        let (connection, window) = (Display::open()?.connection, x11_window(window)?);
        let known = WmSizeHints::get_normal_hints(&connection, window).ok()?;
        let mut hints = known.reply().ok()?.unwrap_or_default();
        let (x, y) = (place.left() as i32, place.top() as i32);
        hints.position = Some((WmSizeHintsSpecification::UserSpecified, x, y));
        hints.set_normal_hints(&connection, window).ok()?;
        connection.sync().ok()
    };
    // Without it, desktops choose the place of new windows themselves.
    ask();
}

pub fn pixels_per_unit(_window: &Window) -> f32 {
    1.0
}

fn x11_window(window: &Window) -> Option<Id> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
        RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
        _ => None,
    }
}

/// Tells the desktop which part of the window is only its shadow, so that it
/// aligns the rest and draws no second one.
pub fn prepare(window: &Window, shade: f32) {
    let announce = || {
        let display = Display::open()?;
        let name = display.atom("_GTK_FRAME_EXTENTS")?;
        let shade = (shade * window.scale_factor() as f32).round() as u32;
        let (window, kind) = (x11_window(window)?, AtomEnum::CARDINAL);
        let connection = &display.connection;
        connection
            .change_property32(PropMode::REPLACE, window, name, kind, &[shade; 4])
            .ok()?;
        connection.sync().ok()
    };
    if shade > 0.0 {
        announce();
    }
}

/// Whether the desktop says that this window is the one in use. While the keys of a
/// shortcut are down, GNOME has the keyboard, and the window seems to have lost it.
pub fn is_in_front(window: &Window) -> Option<bool> {
    let (window, display) = (x11_window(window)?, Display::open()?);
    let active = display.number_of(display.root, "_NET_ACTIVE_WINDOW")?;
    Some(active == window)
}

/// Brings it to the workspace where the Human is, and to the front there.
pub fn raise(window: &Window) {
    /// The workspace of a window that is on all of them.
    const ALL: u32 = u32::MAX;
    /// The Human asked for it. GNOME refuses what a program wants on its own, and says
    /// only that it is ready.
    const BY_THE_HUMAN: u32 = 2;
    let ask = || {
        let (window, display) = (x11_window(window)?, Display::open()?);
        let here = display.number_of(display.root, "_NET_CURRENT_DESKTOP");
        let its = display.number_of(window, "_NET_WM_DESKTOP");
        if let Some(here) = here.filter(|_| its != Some(ALL) && its != here) {
            display.request(window, "_NET_WM_DESKTOP", [here, BY_THE_HUMAN, 0, 0, 0])?;
        }
        display.request(window, "_NET_ACTIVE_WINDOW", [BY_THE_HUMAN, 0, 0, 0, 0])?;
        display.connection.sync().ok()
    };
    ask();
}

/// The desktop gives the focus back when the window is gone.
pub fn leave() {}

/// For cards, which other code shows on Linux.
pub fn screen_for(window: &Window, is_main: bool) -> Option<Screen> {
    match is_main {
        true => {
            let (whole, scale) = super::main_one(window)?;
            let free = whole;
            Some(Screen { whole, free, scale })
        }
        false => current(window),
    }
}

pub fn is_filled(_window: &Window) -> bool {
    false
}

#[derive(Default)]
pub struct Front;

impl Front {
    pub fn remember(&mut self) {}
    pub fn give_back(&mut self) {}
}
