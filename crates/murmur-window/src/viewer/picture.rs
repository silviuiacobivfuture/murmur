//! A picture that is looked at.

use std::sync::Arc;

use eframe::egui::{
    Color32, ColorImage, Context, CursorIcon, Rect, Role, Sense, TextureFilter, TextureHandle,
    TextureOptions, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use image::{RgbaImage, imageops};

use super::{
    stage::Manner,
    zoom::{Fit, Zoom},
};
use crate::text;

/// Small enough for the graphics card of any machine that is in use.
const MAX_SIDE: u32 = 4096;
const ALL: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// A picture, and the copy of it that is on the screen.
#[derive(Clone)]
pub struct Shown {
    pub picture: Arc<RgbaImage>,
    pub texture: TextureHandle,
}

impl Shown {
    /// Takes a while for a large one, so it is called beside the frame.
    pub fn new(ctx: &Context, picture: Arc<RgbaImage>) -> Self {
        let texture = texture(ctx, &picture);
        Self { picture, texture }
    }

    pub fn size(&self) -> Vec2 {
        vec2(self.picture.width() as f32, self.picture.height() as f32)
    }
}

pub fn texture(ctx: &Context, picture: &RgbaImage) -> TextureHandle {
    let most = ctx.input(|input| input.max_texture_side) as u32;
    let most = most.min(MAX_SIDE);
    let longer = picture.width().max(picture.height());
    let small = (longer > most).then(|| {
        let of = |side: u32| (u64::from(side) * u64::from(most) / u64::from(longer)).max(1) as u32;
        imageops::thumbnail(picture, of(picture.width()), of(picture.height()))
    });
    let picture = small.as_ref().unwrap_or(picture);
    let size = [picture.width() as usize, picture.height() as usize];
    let pixels = ColorImage::from_rgba_unmultiplied(size, picture);
    let smooth = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));
    ctx.load_texture("viewer", pixels, smooth)
}

pub struct PictureView {
    pub zoom: Zoom,
    pub shown: Shown,
}

impl PictureView {
    pub fn new(shown: Shown) -> Self {
        Self {
            zoom: Zoom::new(Fit::Picture, vec![shown.size()]),
            shown,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, name: &str) {
        let manner = Manner {
            drags: true,
            ..Manner::plain("Picture")
        };
        let texture = self.shown.texture.id();
        self.zoom.show(ui, manner, |ui, places, _| {
            let Some(place) = places.first() else {
                return;
            };
            let id = ui.scope_id().with("picture");
            let response = ui.interact(*place, id, Sense::hover());
            let name = format!("Picture {}", text::one_line(name, 80));
            response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &name));
            ui.painter().image(texture, *place, ALL, Color32::WHITE);
            hand(ui, response.hovered());
        });
    }
}

/// The pointer shows that a picture can be held and moved.
pub fn hand(ui: &Ui, is_over: bool) {
    if is_over {
        ui.ctx()
            .set_cursor_icon(match ui.input(|input| input.pointer.primary_down()) {
                true => CursorIcon::Grabbing,
                false => CursorIcon::Grab,
            });
    }
}

pub fn paint(ui: &Ui, texture: &TextureHandle, place: Rect) {
    ui.painter().image(texture.id(), place, ALL, Color32::WHITE);
}
