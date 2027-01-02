//! Shows the cards of murmur on macOS and Windows: its own notification boxes, and the
//! files on their way. What is on them comes from elsewhere, as pictures. On Linux a card
//! needs no window of this kind, but the code is checked there as well.

use std::{collections::HashMap, time::Duration};

use eframe::egui::{
    self, Color32, ColorImage, Context, Pos2, Rect, TextureHandle, TextureOptions, Ui, Vec2,
    ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2,
};
use murmur_proto::{OnMonitor, ScreenPlace};
use winit::window::Window;

use crate::{WindowError, native, screen::system, theme};

/// The font of all texts of murmur, so that the program has it only once.
pub const FONT: &[u8] = theme::SANS;

/// How often something can change while cards are there, and while there are none.
const FRAME: Duration = Duration::from_millis(66);
const IDLE: Duration = Duration::from_millis(150);

/// Cards at one place of the screen.
pub struct Card {
    pub place: ScreenPlace,
    /// In points.
    pub size: (f32, f32),
    /// Width, height, and red, green, blue and alpha of each pixel, premultiplied.
    pub pixels: (u32, u32, Vec<u8>),
}

/// Who knows what is on the cards.
pub trait Cards {
    /// `None` once they are not needed any more.
    fn now(&mut self, scale: f32) -> Option<Vec<Card>>;
    /// Whether another program fills the screen, so that nothing may lie on it.
    fn away(&mut self, is_away: bool);
    /// The pointer is on the cards of a place, or on none.
    fn pointer(&mut self, place: Option<ScreenPlace>);
    /// In points from the corner of the cards.
    fn press(&mut self, place: ScreenPlace, at: (f32, f32));
    /// The left top corner for cards of this size on this part of a screen.
    fn corner(&self, place: ScreenPlace, size: Vec2, free: Rect, scale: f32) -> Pos2;
}

/// Shows them until they are not needed any more. Must be called on the main thread.
pub fn run(cards: impl Cards + 'static) -> Result<(), WindowError> {
    let shown = Shown {
        cards,
        open: HashMap::new(),
        #[allow(
            clippy::default_constructed_unit_structs,
            reason = "it holds more on a Mac"
        )]
        front: system::Front::default(),
        was_pressed: false,
    };
    eframe::run_native(
        "murmur-cards",
        native::for_cards(),
        Box::new(|_| Ok(Box::new(shown))),
    )
    .map_err(|error| WindowError::Open(error.to_string()))
}

/// The window of one place.
struct Open {
    /// Where it is. It stays on its screen while it is there.
    free: Rect,
    scale: f32,
    picture: TextureHandle,
    pixels: Vec<u8>,
}

struct Shown<C> {
    cards: C,
    open: HashMap<ScreenPlace, Open>,
    /// The program that the Human works in.
    front: system::Front,
    was_pressed: bool,
}

impl<C: Cards> Shown<C> {
    fn show(&mut self, ctx: &Context, window: &Window, card: Card) {
        let Card {
            place,
            size,
            pixels: (width, height, pixels),
        } = card;
        let image = |pixels: &[u8]| {
            let size = [width as usize, height as usize];
            ColorImage::from_rgba_premultiplied(size, pixels)
        };
        let options = TextureOptions::NEAREST;
        if let Some(open) = self.open.get_mut(&place) {
            if open.pixels != pixels {
                open.picture.set(image(&pixels), options);
                open.pixels = pixels;
            }
        } else {
            let Some(screen) = system::screen_for(window, place.monitor == OnMonitor::Main) else {
                return;
            };
            let picture = ctx.load_texture(format!("{place:?}"), image(&pixels), options);
            let open = Open {
                free: screen.free,
                scale: screen.scale,
                picture,
                pixels,
            };
            self.open.insert(place, open);
        }
        let Some(open) = self.open.get(&place) else {
            return;
        };
        let size = vec2(size.0, size.1);
        let corner = self
            .cards
            .corner(place, size * open.scale, open.free, open.scale);
        // egui counts in points everywhere.
        let corner = corner / open.scale;
        let builder = builder()
            .with_position(corner)
            .with_inner_size(size)
            .with_title("murmur card");
        let (picture, id) = (open.picture.id(), ViewportId::from_hash_of(place));
        let (over, pressed) = ctx.show_viewport_immediate(id, builder, |ui, _| {
            draw(ui, picture, size);
            ui.input(|input| {
                let over = input.pointer.hover_pos();
                (over, over.filter(|_| input.pointer.primary_released()))
            })
        });
        if over.is_some() {
            self.cards.pointer(Some(place));
        }
        if let Some(at) = pressed {
            self.cards.press(place, (at.x, at.y));
            self.was_pressed = true;
        }
    }
}

fn draw(ui: &Ui, picture: egui::TextureId, size: Vec2) {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let at = Rect::from_min_size(Pos2::ZERO, size);
    ui.painter().image(picture, at, whole, Color32::WHITE);
}

/// Above all others, without a frame, and never in front by itself.
pub(crate) fn builder() -> ViewportBuilder {
    ViewportBuilder::default()
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_has_shadow(false)
        .with_taskbar(false)
        .with_active(false)
        .with_always_on_top()
}

impl<C: Cards> eframe::App for Shown<C> {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let Some(window) = frame.winit_window() else {
            return;
        };
        if std::mem::take(&mut self.was_pressed) {
            // A press brought murmur to the front. What was there gets the keyboard back.
            self.front.give_back();
        }
        self.front.remember();
        self.cards.away(system::is_filled(window));
        let Some(cards) = self.cards.now(ctx.pixels_per_point()) else {
            return ctx.send_viewport_cmd(ViewportCommand::Close);
        };
        self.open
            .retain(|place, _| cards.iter().any(|card| card.place == *place));
        let wait = if cards.is_empty() { IDLE } else { FRAME };
        self.cards.pointer(None);
        for card in cards {
            self.show(&ctx, window, card);
        }
        ctx.request_repaint_after(wait);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}
