//! The cards on Wayland, through the layer shell that COSMIC, sway, KDE and others have.
//! GNOME has none: there no program can choose a place, and the notifications of the
//! system take over.
//!
//! The layer is the one below fullscreen windows and below a locked screen, so the desktop
//! itself keeps the cards away then.

mod heard;

use std::{collections::HashMap, io::Write, os::fd::AsFd};

use murmur_proto::{OnMonitor, ScreenPlace};
use wayland_client::{
    Connection, EventQueue, Proxy,
    backend::WaylandError,
    globals::registry_queue_init,
    protocol::{
        wl_compositor::WlCompositor,
        wl_output::WlOutput,
        wl_pointer::WlPointer,
        wl_seat::WlSeat,
        wl_shm::{self, WlShm},
        wl_surface::WlSurface,
    },
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

use super::{
    screen::Stack,
    thread::{Event, Surface},
};
use crate::{
    DesktopError,
    badge::window::{dimensions, pixels},
};

fn failed(error: impl ToString) -> DesktopError {
    DesktopError::NoDisplay(error.to_string())
}

/// Cards at one place.
struct Shown {
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    size: (u32, u32),
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.layer.destroy();
        self.surface.destroy();
    }
}

/// What the desktop told.
#[derive(Default)]
struct State {
    /// Surfaces that may be drawn now.
    ready: Vec<WlSurface>,
    /// The desktop took these away, such as with their screen.
    closed: Vec<WlSurface>,
    scales: HashMap<u32, i32>,
    pointer: Option<WlPointer>,
    under: Option<WlSurface>,
    at: (f32, f32),
    /// Surface and place of each thing that happened. `None`: the pointer came or went.
    happened: Vec<Happened>,
}

type Happened = (Option<WlSurface>, Option<(f32, f32)>);

pub(super) struct Wayland {
    queue: EventQueue<State>,
    state: State,
    compositor: WlCompositor,
    shm: WlShm,
    shell: ZwlrLayerShellV1,
    main: Option<WlOutput>,
    shown: HashMap<ScreenPlace, Shown>,
}

impl Wayland {
    pub fn open() -> Result<Self, DesktopError> {
        let connection = Connection::connect_to_env().map_err(failed)?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection).map_err(failed)?;
        let handle = queue.handle();
        let shell = globals.bind(&handle, 1..=4, ());
        let shell = shell.map_err(|_| DesktopError::NoPlaces)?;
        // From version 4 on, a picture can have more pixels than points.
        let compositor = globals.bind(&handle, 4..=6, ()).map_err(failed)?;
        let shm = globals.bind(&handle, 1..=1, ()).map_err(failed)?;
        // Without a pointer, the cards can still be read.
        let _seat: Result<WlSeat, _> = globals.bind(&handle, 1..=5, ());
        let list = globals.contents().clone_list();
        let outputs = list
            .iter()
            .filter(|global| global.interface == WlOutput::interface().name);
        let registry = globals.registry();
        let outputs: Vec<WlOutput> = outputs
            .map(|global| registry.bind(global.name, global.version.min(2), &handle, ()))
            .collect();
        let mut state = State::default();
        queue.roundtrip(&mut state).map_err(failed)?;
        Ok(Self {
            queue,
            state,
            compositor,
            shm,
            shell,
            // Wayland has no word for the main one. Desktops name it first.
            main: outputs.into_iter().next(),
            shown: HashMap::new(),
        })
    }

    fn create(&mut self, place: ScreenPlace, size: (u32, u32)) -> Result<Shown, DesktopError> {
        let handle = self.queue.handle();
        let surface = self.compositor.create_surface(&handle, ());
        let output = match place.monitor {
            // The desktop takes the one that is in use.
            OnMonitor::Pointer => None,
            OnMonitor::Main => self.main.as_ref(),
        };
        let name = "murmur".to_owned();
        let layer = self.shell.get_layer_surface(
            &surface,
            output,
            Layer::Top,
            name,
            &handle,
            surface.clone(),
        );
        let (width, height) = size;
        layer.set_size(width, height);
        layer.set_anchor(anchor(place));
        let edge = i32::from(place.edge);
        layer.set_margin(edge, edge, edge, edge);
        layer.set_exclusive_zone(0);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        surface.commit();
        // It may be drawn only after the desktop agreed.
        for _ in 0..3 {
            self.queue.roundtrip(&mut self.state).map_err(failed)?;
            if self.state.ready.contains(&surface) {
                break;
            }
        }
        if !self.state.ready.contains(&surface) {
            return Err(failed("the desktop does not show the card"));
        }
        self.state.ready.retain(|one| *one != surface);
        Ok(Shown {
            surface,
            layer,
            size,
        })
    }

    fn draw(&self, shown: &mut Shown, stack: &Stack) -> Result<(), DesktopError> {
        let handle = self.queue.handle();
        let (width, height) = dimensions(&stack.picture.pixels);
        let mut file = tempfile::tempfile().map_err(failed)?;
        file.write_all(&pixels(&stack.picture.pixels))
            .map_err(failed)?;
        let (width, height) = (i32::from(width), i32::from(height));
        let line = width * 4;
        let pool = self
            .shm
            .create_pool(file.as_fd(), line * height, &handle, ());
        let format = wl_shm::Format::Argb8888;
        let buffer = pool.create_buffer(0, width, height, line, format, &handle, ());
        pool.destroy();

        let size = points(stack);
        if shown.size != size {
            shown.size = size;
            shown.layer.set_size(size.0, size.1);
        }
        // Between the cards, a press reaches what is below.
        let region = self.compositor.create_region(&handle, ());
        for (_, (x, y, width, height)) in &stack.picture.cards {
            region.add(*x as i32, *y as i32, *width as i32, *height as i32);
        }
        let surface = &shown.surface;
        surface.set_input_region(Some(&region));
        region.destroy();
        surface.set_buffer_scale(self.scale_now());
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, width, height);
        surface.commit();
        Ok(())
    }

    /// The largest of all screens, so that the cards are sharp on each.
    fn scale_now(&self) -> i32 {
        let largest = self.state.scales.values().copied().max();
        largest.unwrap_or(1).clamp(1, 4)
    }

    /// Reads what the desktop sent, without waiting for more.
    fn read(&mut self) -> Result<(), DesktopError> {
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(failed)?;
        self.queue.flush().map_err(failed)?;
        if let Some(reading) = self.queue.prepare_read() {
            match reading.read() {
                Ok(_) => {}
                Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(failed(error)),
            }
        }
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(failed)?;
        Ok(())
    }

    fn place_of(&self, surface: &WlSurface) -> Option<ScreenPlace> {
        let mut all = self.shown.iter();
        all.find(|(_, shown)| shown.surface == *surface)
            .map(|(place, _)| *place)
    }
}

/// A picture has whole pixels, and so the surface has whole points.
fn points(stack: &Stack) -> (u32, u32) {
    let (width, height) = stack.picture.size;
    (width.ceil() as u32, height.ceil() as u32)
}

/// The edges that the cards hold on to. In the middle they hold on to none.
fn anchor(place: ScreenPlace) -> Anchor {
    let (column, row) = place.spot.cell();
    let across = match column {
        0 => Anchor::Left,
        1 => Anchor::empty(),
        _ => Anchor::Right,
    };
    let along = match row {
        0 => Anchor::Top,
        1 => Anchor::empty(),
        _ => Anchor::Bottom,
    };
    across | along
}

impl Surface for Wayland {
    fn scale(&self) -> f32 {
        self.scale_now() as f32
    }

    fn show(&mut self, stacks: &[Stack]) -> Result<(), DesktopError> {
        self.shown
            .retain(|place, _| stacks.iter().any(|stack| stack.place == *place));
        for stack in stacks {
            let mut shown = match self.shown.remove(&stack.place) {
                Some(shown) => shown,
                None => self.create(stack.place, points(stack))?,
            };
            self.draw(&mut shown, stack)?;
            self.shown.insert(stack.place, shown);
        }
        self.queue.flush().map_err(failed)
    }

    fn events(&mut self) -> Result<Vec<Event>, DesktopError> {
        self.read()?;
        let closed = std::mem::take(&mut self.state.closed);
        self.shown
            .retain(|_, shown| !closed.contains(&shown.surface));
        self.state.ready.clear();
        let happened = std::mem::take(&mut self.state.happened);
        let mut events = Vec::new();
        for (surface, at) in happened {
            let place = surface.and_then(|surface| self.place_of(&surface));
            match (place, at) {
                (Some(place), Some(at)) => events.push(Event::Press(place, at)),
                (_, Some(_)) => {}
                (place, None) => events.push(Event::Pointer(place)),
            }
        }
        Ok(events)
    }

    /// The desktop itself keeps this layer below fullscreen windows and the lock.
    fn is_away(&mut self) -> Result<bool, DesktopError> {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use murmur_proto::Spot;

    use super::*;

    #[test]
    fn cards_hold_on_to_the_edges_of_their_place() {
        let at = |spot| {
            anchor(ScreenPlace {
                spot,
                monitor: OnMonitor::Pointer,
                edge: 24,
            })
        };
        assert_eq!(at(Spot::TopRight), Anchor::Top | Anchor::Right);
        assert_eq!(at(Spot::Left), Anchor::Left);
        assert_eq!(at(Spot::Middle), Anchor::empty());
    }
}
