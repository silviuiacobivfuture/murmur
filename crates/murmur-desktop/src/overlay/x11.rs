//! The cards on X11, such as with i3. Their windows belong to no window manager, so they
//! never have the keyboard, and a press on them changes no focus.

use std::collections::HashMap;

use murmur_proto::{OnMonitor, ScreenPlace};
use x11rb::{
    COPY_FROM_PARENT,
    connection::Connection,
    protocol::{
        Event as XEvent,
        composite::ConnectionExt as _,
        randr::ConnectionExt as _,
        shape::{ConnectionExt as _, SK, SO},
        xproto::{
            AtomEnum, ClipOrdering, ColormapAlloc, ConfigureWindowAux, ConnectionExt, CreateGCAux,
            CreateWindowAux, EventMask, Gcontext, ImageFormat, MapState, PropMode, StackMode,
            Window as Id, WindowClass,
        },
    },
    wrapper::ConnectionExt as _,
};

use super::{
    place::{Bounds, corner},
    screen::Stack,
    shape::round_rows,
    thread::{Event, Surface},
};
use crate::{
    DesktopError,
    badge::{
        layout::Rect,
        window::{Display, dimensions, pixels},
    },
    paint::Area,
    x11::{self, XError},
};

/// A request cannot be longer on every server.
const MAX_BYTES: usize = 200 * 1024;

struct Window {
    id: Id,
    gc: Gcontext,
    /// Where it is, and how large.
    at: Option<((i32, i32), (u16, u16))>,
    pixels: Vec<u8>,
    shape: Vec<(u64, Area)>,
}

pub(super) struct X11 {
    display: Display,
    depth: u8,
    /// Only with a compositor.
    visual: Option<u32>,
    windows: HashMap<ScreenPlace, Window>,
}

impl X11 {
    pub fn open(name: Option<&str>) -> Result<Self, DesktopError> {
        let display = Display::open(name)?;
        let (depth, visual) = display.format()?;
        Ok(Self {
            display,
            depth,
            visual,
            windows: HashMap::new(),
        })
    }

    fn create(&self) -> Result<Window, XError> {
        let (connection, root) = (&self.display.connection, self.display.root);
        let id = connection.generate_id()?;
        let events = EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::ENTER_WINDOW
            | EventMask::LEAVE_WINDOW
            | EventMask::EXPOSURE;
        let mut settings = CreateWindowAux::new()
            .override_redirect(1)
            .background_pixel(0)
            .border_pixel(0)
            .event_mask(events);
        let mut visual = COPY_FROM_PARENT;
        if let Some(argb) = self.visual {
            let colormap = connection.generate_id()?;
            connection.create_colormap(ColormapAlloc::NONE, colormap, root, argb)?;
            settings = settings.colormap(colormap);
            visual = argb;
        }
        let kind = WindowClass::INPUT_OUTPUT;
        connection
            .create_window(self.depth, id, root, 0, 0, 1, 1, 0, kind, visual, &settings)?
            .check()?;
        let gc = connection.generate_id()?;
        connection.create_gc(gc, id, &CreateGCAux::new())?;
        let (replace, string) = (PropMode::REPLACE, AtomEnum::STRING);
        let class = b"murmur-card\0murmur-card\0";
        connection.change_property8(replace, id, AtomEnum::WM_NAME, string, b"murmur card")?;
        connection.change_property8(replace, id, AtomEnum::WM_CLASS, string, class)?;
        let kind = x11::atom(connection, "_NET_WM_WINDOW_TYPE")?;
        let notification = x11::atom(connection, "_NET_WM_WINDOW_TYPE_NOTIFICATION")?;
        connection.change_property32(replace, id, kind, AtomEnum::ATOM, &[notification])?;
        // picom would otherwise draw a square shadow behind the round cards.
        let shadow = x11::atom(connection, "_COMPTON_SHADOW")?;
        connection.change_property32(replace, id, shadow, AtomEnum::CARDINAL, &[0])?;
        Ok(Window {
            id,
            gc,
            at: None,
            pixels: Vec::new(),
            shape: Vec::new(),
        })
    }

    /// The screen that the Human chose, as far as this desktop tells.
    fn monitor(&self, which: OnMonitor) -> Result<Bounds, XError> {
        let (connection, root) = (&self.display.connection, self.display.root);
        let all = self.display.monitors()?;
        let found = match which {
            OnMonitor::Pointer => {
                let pointer = connection.query_pointer(root)?.reply()?;
                let at = (pointer.root_x.into(), pointer.root_y.into());
                all.iter().find(|one| one.contains(at)).copied()
            }
            OnMonitor::Main => {
                let known = connection.randr_get_monitors(root, true)?.reply();
                let known = known.map(|reply| reply.monitors).unwrap_or_default();
                let main = known.iter().find(|one| one.primary);
                main.map(|one| Rect {
                    x: one.x.into(),
                    y: one.y.into(),
                    width: one.width.into(),
                    height: one.height.into(),
                })
            }
        };
        let found = found.or_else(|| all.first().copied());
        let Rect {
            x,
            y,
            width,
            height,
        } = found.ok_or_else(|| XError("the X server has no screen".into()))?;
        Ok(Bounds {
            x: x as f32,
            y: y as f32,
            width: width as f32,
            height: height as f32,
        })
    }

    fn put(&self, window: &mut Window, stack: &Stack) -> Result<(), XError> {
        let connection = &self.display.connection;
        let (width, height) = dimensions(&stack.picture.pixels);
        // It stays on its screen while it is there, wherever the pointer goes.
        let is_same = window.at.is_some_and(|(_, size)| size == (width, height));
        if !is_same {
            let scale = self.display.scale;
            let size = (f32::from(width), f32::from(height));
            let bounds = self.bounds_of(window, stack.place)?;
            let (x, y) = corner(stack.place, size, bounds, scale);
            let (x, y) = (x as i32, y as i32);
            let to = ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(u32::from(width))
                .height(u32::from(height))
                .stack_mode(StackMode::ABOVE);
            connection.configure_window(window.id, &to)?;
            window.at = Some(((x, y), (width, height)));
        }
        if !is_same || window.shape != stack.picture.cards {
            window.shape.clone_from(&stack.picture.cards);
            self.shape(window.id, &window.shape)?;
        }
        window.pixels = pixels(&stack.picture.pixels);
        connection.map_window(window.id)?;
        self.paint(window)
    }

    /// The screen that it is on already, or the one that the place names.
    fn bounds_of(&self, window: &Window, place: ScreenPlace) -> Result<Bounds, XError> {
        if let Some(((x, y), _)) = window.at {
            let all = self.display.monitors()?;
            if let Some(one) = all.iter().find(|one| one.contains((x, y))) {
                return Ok(Bounds {
                    x: one.x as f32,
                    y: one.y as f32,
                    width: one.width as f32,
                    height: one.height as f32,
                });
            }
        }
        self.monitor(place.monitor)
    }

    /// Between the cards, a press reaches what is below. Without a compositor nothing is
    /// drawn there as well.
    fn shape(&self, window: Id, cards: &[(u64, Area)]) -> Result<(), XError> {
        let connection = &self.display.connection;
        let scale = self.display.scale;
        let mut rows = Vec::new();
        for (_, area) in cards {
            rows.extend(round_rows(*area, scale));
        }
        let order = ClipOrdering::UNSORTED;
        connection.shape_rectangles(SO::SET, SK::INPUT, order, window, 0, 0, &rows)?;
        if self.visual.is_none() {
            connection.shape_rectangles(SO::SET, SK::BOUNDING, order, window, 0, 0, &rows)?;
        }
        Ok(())
    }

    fn paint(&self, window: &Window) -> Result<(), XError> {
        let Some((_, (width, _))) = window.at else {
            return Ok(());
        };
        let connection = &self.display.connection;
        let line = usize::from(width) * 4;
        let rows = (MAX_BYTES / line.max(1)).max(1);
        for (index, part) in window.pixels.chunks(line.max(1) * rows).enumerate() {
            let height = (part.len() / line.max(1)) as u16;
            let y = (index * rows) as i16;
            let format = ImageFormat::Z_PIXMAP;
            let (to, gc) = (window.id, window.gc);
            connection.put_image(format, to, gc, width, height, 0, y, 0, self.depth, part)?;
        }
        Ok(connection.flush()?)
    }

    fn place_of(&self, id: Id) -> Option<ScreenPlace> {
        let mut all = self.windows.iter();
        all.find(|(_, one)| one.id == id).map(|(place, _)| *place)
    }

    fn read(&self) -> Result<Vec<Event>, XError> {
        /// The left button.
        const LEFT: u8 = 1;
        let mut events = Vec::new();
        let scale = self.display.scale;
        while let Some(event) = self.display.connection.poll_for_event()? {
            match event {
                XEvent::EnterNotify(event) => {
                    events.push(Event::Pointer(self.place_of(event.event)));
                }
                XEvent::LeaveNotify(_) => events.push(Event::Pointer(None)),
                XEvent::ButtonRelease(event) if event.detail == LEFT => {
                    if let Some(place) = self.place_of(event.event) {
                        let at = (f32::from(event.event_x), f32::from(event.event_y));
                        events.push(Event::Press(place, (at.0 / scale, at.1 / scale)));
                    }
                }
                XEvent::Expose(event) if event.count == 0 => {
                    let mut all = self.windows.values();
                    if let Some(window) = all.find(|one| one.id == event.window) {
                        self.paint(window)?;
                    }
                }
                _ => {}
            }
        }
        Ok(events)
    }

    /// Lockers such as i3lock cover a whole screen with a window that belongs to no window
    /// manager. Texts must not lie on top of it.
    fn is_covered(&self) -> Result<bool, XError> {
        let connection = &self.display.connection;
        let monitors = self.display.monitors()?;
        let tree = connection.query_tree(self.display.root)?.reply()?;
        let is_own = |id: Id| self.windows.values().any(|one| one.id == id);
        let mut asked = Vec::new();
        for id in tree.children.into_iter().filter(|id| !is_own(*id)) {
            let about = connection.get_window_attributes(id)?;
            asked.push((id, about, connection.get_geometry(id)?));
        }
        for (id, about, size) in asked {
            // The window may have closed since it was listed.
            let (Ok(about), Ok(size)) = (about.reply(), size.reply()) else {
                continue;
            };
            let is_seen = about.override_redirect
                && about.map_state == MapState::VIEWABLE
                && about.class == WindowClass::INPUT_OUTPUT;
            let covers = |one: &Rect| {
                let (x, y) = (i32::from(size.x), i32::from(size.y));
                x <= one.x
                    && y <= one.y
                    && x + i32::from(size.width) >= one.x + one.width
                    && y + i32::from(size.height) >= one.y + one.height
            };
            if is_seen && monitors.iter().any(covers) && !self.is_compositor(id) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Compositors draw on a window of their own, which covers all screens.
    fn is_compositor(&self, id: Id) -> bool {
        let connection = &self.display.connection;
        let ask = || {
            connection
                .composite_query_version(0, 4)
                .ok()?
                .reply()
                .ok()?;
            let asked = connection.composite_get_overlay_window(self.display.root);
            Some(asked.ok()?.reply().ok()?.overlay_win)
        };
        self.visual.is_some() && ask() == Some(id)
    }
}

impl Surface for X11 {
    fn scale(&self) -> f32 {
        self.display.scale
    }

    fn show(&mut self, stacks: &[Stack]) -> Result<(), DesktopError> {
        let is_gone = |place: &ScreenPlace| !stacks.iter().any(|stack| stack.place == *place);
        let gone: Vec<_> = self.windows.keys().copied().filter(is_gone).collect();
        for window in gone.iter().filter_map(|place| self.windows.remove(place)) {
            let destroyed = self.display.connection.destroy_window(window.id);
            destroyed.map_err(XError::from)?;
        }
        for stack in stacks {
            let mut window = match self.windows.remove(&stack.place) {
                Some(window) => window,
                None => self.create()?,
            };
            self.put(&mut window, stack)?;
            self.windows.insert(stack.place, window);
        }
        let flushed = self.display.connection.flush();
        Ok(flushed.map_err(XError::from)?)
    }

    fn events(&mut self) -> Result<Vec<Event>, DesktopError> {
        Ok(self.read()?)
    }

    fn is_away(&mut self) -> Result<bool, DesktopError> {
        Ok(self.display.has_fullscreen()? || self.is_covered()?)
    }
}
