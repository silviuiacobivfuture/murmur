//! The badge's X11 window. It exists only while there is something to show.

use tiny_skia::Pixmap;
use x11rb::{
    COPY_FROM_PARENT, NONE,
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        shape::{ConnectionExt as _, SK, SO},
        xproto::{
            AtomEnum, ClipOrdering, ColormapAlloc, ConfigureWindowAux, ConnectionExt, CreateGCAux,
            CreateWindowAux, Gcontext, ImageFormat, ImageOrder, MapState, PropMode, Rectangle,
            Screen, StackMode, VisualClass, Visualid, Window as Id, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use super::layout::{Rect, pill_rows, place};
use crate::{
    DesktopError,
    x11::{self, XError},
};

/// Limits how many windows are asked whether they are fullscreen.
const MAX_WINDOWS: usize = 512;

/// A connection to the display, before anything is shown on it.
pub(crate) struct Display {
    pub connection: RustConnection,
    pub root: Id,
    screen: usize,
    pub scale: f32,
}

impl Display {
    pub fn open(name: Option<&str>) -> Result<Self, DesktopError> {
        if name.is_none() && std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return Err(DesktopError::NoDisplay(
                "Wayland does not tell programs where the pointer is".into(),
            ));
        }
        let (connection, root) = x11::connect(name)?;
        let roots = &connection.setup().roots;
        let screen = roots.iter().position(|screen| screen.root == root);
        let mut display = Self {
            screen: screen.unwrap_or_default(),
            connection,
            root,
            scale: 1.0,
        };
        display.scale = display.find_scale().unwrap_or(1.0);
        Ok(display)
    }

    fn screen(&self) -> Result<&Screen, XError> {
        let roots = &self.connection.setup().roots;
        roots
            .get(self.screen)
            .ok_or_else(|| XError("the X server has no screen".into()))
    }

    /// From `Xft.dpi`, the setting other programs scale their text by.
    fn find_scale(&self) -> Option<f32> {
        let (property, kind) = (AtomEnum::RESOURCE_MANAGER, AtomEnum::STRING);
        let request = self
            .connection
            .get_property(false, self.root, property, kind, 0, 256 * 1024);
        let resources = request.ok()?.reply().ok()?.value;
        let resources = String::from_utf8_lossy(&resources);
        let dpi = resources
            .lines()
            .find_map(|line| line.strip_prefix("Xft.dpi:"))?;
        let dpi: f32 = dpi.trim().parse().ok()?;
        dpi.is_finite().then(|| (dpi / 96.0).clamp(1.0, 4.0))
    }

    /// Whether any visible window is fullscreen, on any monitor.
    pub fn has_fullscreen(&self) -> Result<bool, XError> {
        let connection = &self.connection;
        let clients = x11::atom(connection, "_NET_CLIENT_LIST")?;
        let state = x11::atom(connection, "_NET_WM_STATE")?;
        let fullscreen = x11::atom(connection, "_NET_WM_STATE_FULLSCREEN")?;
        let mut windows = x11::values(connection, self.root, clients)?;
        windows.truncate(MAX_WINDOWS);
        let mut states = Vec::new();
        for window in windows {
            let any = AtomEnum::ANY;
            let request = connection.get_property(false, window, state, any, 0, 64)?;
            states.push((window, request));
        }
        for (window, request) in states {
            // The window may have closed since it was listed.
            let Ok(reply) = request.reply() else { continue };
            let is_set = reply
                .value32()
                .is_some_and(|mut states| states.any(|state| state == fullscreen));
            if !is_set {
                continue;
            }
            // Windows on hidden workspaces do not count.
            let attributes = connection.get_window_attributes(window)?.reply();
            if attributes.is_ok_and(|a| a.map_state == MapState::VIEWABLE) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The ARGB visual, if a compositor will blend windows that use it.
    pub fn blended_visual(&self) -> Result<Option<Visualid>, XError> {
        let name = format!("_NET_WM_CM_S{}", self.screen);
        let manager = x11::atom(&self.connection, &name)?;
        let owner = self.connection.get_selection_owner(manager)?.reply()?;
        if owner.owner == NONE {
            return Ok(None);
        }
        let depths = &self.screen()?.allowed_depths;
        Ok(depths
            .iter()
            .filter(|depth| depth.depth == 32)
            .flat_map(|depth| &depth.visuals)
            .find(|visual| visual.class == VisualClass::TRUE_COLOR && visual.red_mask == 0xff_0000)
            .map(|visual| visual.visual_id))
    }

    pub fn monitors(&self) -> Result<Vec<Rect>, XError> {
        let request = self.connection.randr_get_monitors(self.root, true)?;
        let monitors: Vec<_> = request
            .reply()
            .map(|reply| reply.monitors)
            .unwrap_or_default()
            .iter()
            .map(|monitor| Rect {
                x: monitor.x.into(),
                y: monitor.y.into(),
                width: monitor.width.into(),
                height: monitor.height.into(),
            })
            .collect();
        if !monitors.is_empty() {
            return Ok(monitors);
        }
        let screen = self.screen()?;
        Ok(vec![Rect {
            x: 0,
            y: 0,
            width: screen.width_in_pixels.into(),
            height: screen.height_in_pixels.into(),
        }])
    }

    /// The depth of a window that is drawn here, and its visual if it will be blended.
    pub fn format(&self) -> Result<(u8, Option<Visualid>), XError> {
        let blended = self.blended_visual()?;
        let setup = self.connection.setup();
        let depth = match blended {
            Some(_) => 32,
            None => self.screen()?.root_depth,
        };
        let is_32_bit = setup
            .pixmap_formats
            .iter()
            .any(|format| format.depth == depth && format.bits_per_pixel == 32);
        if !is_32_bit || setup.image_byte_order != ImageOrder::LSB_FIRST {
            return Err(XError(format!("colour depth {depth} is not supported")));
        }
        Ok((depth, blended))
    }

    /// Shows a drawn badge in a new window beside the pointer.
    pub fn show(self, picture: &Pixmap) -> Result<Window, XError> {
        let (depth, blended) = self.format()?;
        let connection = &self.connection;
        let window = connection.generate_id()?;
        // Being override-redirect keeps the window manager from placing,
        // framing or focusing it.
        let mut settings = CreateWindowAux::new()
            .override_redirect(1)
            .background_pixel(0)
            .border_pixel(0);
        let mut visual = COPY_FROM_PARENT;
        if let Some(argb) = blended {
            let colormap = connection.generate_id()?;
            connection.create_colormap(ColormapAlloc::NONE, colormap, self.root, argb)?;
            settings = settings.colormap(colormap);
            visual = argb;
        }
        let kind = WindowClass::INPUT_OUTPUT;
        let (width, height) = dimensions(picture);
        connection
            .create_window(
                depth, window, self.root, 0, 0, width, height, 0, kind, visual, &settings,
            )?
            .check()?;
        let gc = connection.generate_id()?;
        connection.create_gc(gc, window, &CreateGCAux::new())?;
        self.describe(window)?;
        // No input region at all: clicks reach whatever is below.
        let unsorted = ClipOrdering::UNSORTED;
        connection
            .shape_rectangles(SO::SET, SK::INPUT, unsorted, window, 0, 0, &[])?
            .check()?;

        let monitors = self.monitors()?;
        let mut window = Window {
            display: self,
            window,
            gc,
            depth,
            monitors,
            size: (0, 0),
            position: None,
        };
        window.follow()?;
        window.draw(picture)?;
        window.follow()?;
        window.display.connection.map_window(window.window)?;
        window.raise()?;
        Ok(window)
    }

    fn describe(&self, window: Id) -> Result<(), XError> {
        let connection = &self.connection;
        let (replace, string) = (PropMode::REPLACE, AtomEnum::STRING);
        let class = b"murmur-badge\0murmur-badge\0";
        connection.change_property8(replace, window, AtomEnum::WM_NAME, string, b"murmur badge")?;
        connection.change_property8(replace, window, AtomEnum::WM_CLASS, string, class)?;
        let kind = x11::atom(connection, "_NET_WM_WINDOW_TYPE")?;
        let tooltip = x11::atom(connection, "_NET_WM_WINDOW_TYPE_TOOLTIP")?;
        connection.change_property32(replace, window, kind, AtomEnum::ATOM, &[tooltip])?;
        // picom would otherwise draw a square shadow behind the round badge.
        let shadow = x11::atom(connection, "_COMPTON_SHADOW")?;
        connection.change_property32(replace, window, shadow, AtomEnum::CARDINAL, &[0])?;
        Ok(())
    }
}

/// Closing the connection when this is dropped removes the window.
pub(crate) struct Window {
    pub display: Display,
    window: Id,
    gc: Gcontext,
    depth: u8,
    monitors: Vec<Rect>,
    size: (u16, u16),
    position: Option<(i32, i32)>,
}

impl Window {
    pub fn draw(&mut self, picture: &Pixmap) -> Result<(), XError> {
        let connection = &self.display.connection;
        let (width, height) = dimensions(picture);
        if self.size != (width, height) {
            self.size = (width, height);
            let size = ConfigureWindowAux::new()
                .width(u32::from(width))
                .height(u32::from(height));
            connection.configure_window(self.window, &size)?;
            if self.depth != 32 {
                let rows: Vec<_> = pill_rows(width, height)
                    .into_iter()
                    .map(|(x, y, width)| Rectangle {
                        x: x as i16,
                        y: y as i16,
                        width,
                        height: 1,
                    })
                    .collect();
                let order = ClipOrdering::YX_BANDED;
                let (set, bounding) = (SO::SET, SK::BOUNDING);
                connection.shape_rectangles(set, bounding, order, self.window, 0, 0, &rows)?;
            }
            // Its new size may not fit where it was.
            self.position = None;
        }
        let pixels = pixels(picture);
        let format = ImageFormat::Z_PIXMAP;
        connection.put_image(
            format,
            self.window,
            self.gc,
            width,
            height,
            0,
            0,
            0,
            self.depth,
            &pixels,
        )?;
        Ok(connection.flush()?)
    }

    /// Moves to the pointer if it moved.
    pub fn follow(&mut self) -> Result<(), XError> {
        let connection = &self.display.connection;
        let pointer = connection.query_pointer(self.display.root)?.reply()?;
        let position = place(
            (pointer.root_x.into(), pointer.root_y.into()),
            (self.size.0.into(), self.size.1.into()),
            &self.monitors,
            self.display.scale,
        );
        if self.position != Some(position) {
            self.position = Some(position);
            let (x, y) = position;
            let to = ConfigureWindowAux::new().x(x).y(y);
            connection.configure_window(self.window, &to)?;
            connection.flush()?;
        }
        // Nothing subscribes to events, but errors would pile up unread.
        while connection.poll_for_event()?.is_some() {}
        Ok(())
    }

    /// Windows opened since then may cover it.
    pub fn raise(&self) -> Result<(), XError> {
        let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        let connection = &self.display.connection;
        connection.configure_window(self.window, &above)?;
        Ok(connection.flush()?)
    }
}

/// Both sides use premultiplied colours; X and Wayland want blue first.
pub(crate) fn pixels(picture: &Pixmap) -> Vec<u8> {
    let all = picture.pixels().iter();
    all.flat_map(|p| [p.blue(), p.green(), p.red(), p.alpha()])
        .collect()
}

pub(crate) fn dimensions(picture: &Pixmap) -> (u16, u16) {
    let pixels = |length: u32| u16::try_from(length).unwrap_or(u16::MAX);
    (pixels(picture.width()), pixels(picture.height()))
}
