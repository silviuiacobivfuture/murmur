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
    protocol::xproto::{Atom, AtomEnum, ConnectionExt, PropMode, Window as Id},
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

    /// What bars and docks leave of all screens together.
    fn work_area(&self) -> Option<Rect> {
        let numbers = |name: &str, count: u32| {
            let (kind, name) = (AtomEnum::CARDINAL, self.atom(name)?);
            let asked = self
                .connection
                .get_property(false, self.root, name, kind, 0, count);
            let values: Vec<u32> = asked.ok()?.reply().ok()?.value32()?.collect();
            Some(values)
        };
        let desktop = numbers("_NET_CURRENT_DESKTOP", 1).and_then(|found| found.first().copied());
        let areas = numbers("_NET_WORKAREA", 4 * 64)?;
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

/// The desktop gives the focus back when the window is gone.
pub fn leave() {}
