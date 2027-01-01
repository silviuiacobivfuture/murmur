//! Makes the new picture: draws the marks on the pixels, cuts it and turns it. The sheet
//! shows the same marks with the painter of the window.

use std::io::Cursor;

use eframe::egui::{Color32, Context, Pos2, pos2, vec2};
use image::{
    GrayImage, ImageFormat, Luma, RgbaImage,
    codecs::jpeg::JpegEncoder,
    imageops::{self, FilterType},
};

use super::marks::{Mark, Tool, Value};
use crate::theme;

const QUALITY: u8 = 92;
/// Larger letters are made from these, in pixels.
const LETTERS: f32 = 160.0;

/// How much of each pixel a mark covers, in a part of the picture.
struct Cover {
    left: i64,
    top: i64,
    width: i64,
    height: i64,
    share: Vec<f32>,
}

impl Cover {
    /// Around these points, as far as the picture goes.
    fn new(picture: &RgbaImage, points: &[Pos2], beside: f32) -> Self {
        let least = |of: fn(&Pos2) -> f32| points.iter().map(of).fold(f32::MAX, f32::min);
        let most = |of: fn(&Pos2) -> f32| points.iter().map(of).fold(f32::MIN, f32::max);
        let (width, height) = (i64::from(picture.width()), i64::from(picture.height()));
        let from = |at: f32| ((at - beside).floor() as i64).max(0);
        let (left, top) = (from(least(|at| at.x)), from(least(|at| at.y)));
        let until = |at: f32, end: i64| ((at + beside).ceil() as i64).min(end);
        let right = until(most(|at| at.x), width).max(left);
        let bottom = until(most(|at| at.y), height).max(top);
        let (width, height) = (right - left, bottom - top);
        Self {
            left,
            top,
            width,
            height,
            share: vec![0.0; (width * height) as usize],
        }
    }

    fn add(&mut self, x: i64, y: i64, share: f32) {
        let (x, y) = (x - self.left, y - self.top);
        if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
            let place = &mut self.share[(y * self.width + x) as usize];
            *place = place.max(share);
        }
    }

    /// A line with round ends.
    fn line(&mut self, from: Pos2, to: Pos2, wide: f32) {
        let half = wide / 2.0;
        let reach = half + 1.0;
        let way = to - from;
        let length = way.length_sq().max(f32::EPSILON);
        let (left, right) = (from.x.min(to.x) - reach, from.x.max(to.x) + reach);
        let (top, bottom) = (from.y.min(to.y) - reach, from.y.max(to.y) + reach);
        for y in self.rows(top, bottom) {
            for x in self.columns(left, right) {
                let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
                let along = ((at - from).dot(way) / length).clamp(0.0, 1.0);
                let far = at.distance(from + way * along);
                self.add(x, y, (half + 0.5 - far).clamp(0.0, 1.0));
            }
        }
    }

    fn rows(&self, from: f32, until: f32) -> std::ops::Range<i64> {
        (from.floor() as i64).max(self.top)..(until.ceil() as i64).min(self.top + self.height)
    }

    fn columns(&self, from: f32, until: f32) -> std::ops::Range<i64> {
        (from.floor() as i64).max(self.left)..(until.ceil() as i64).min(self.left + self.width)
    }

    fn triangle(&mut self, mut corners: [Pos2; 3]) {
        let [a, b, c] = corners;
        if (b - a).rot90().dot(c - a) > 0.0 {
            corners.swap(1, 2);
        }
        for y in self.top..self.top + self.height {
            for x in self.left..self.left + self.width {
                let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
                let outside = (0..3).map(|side| {
                    let (from, to) = (corners[side], corners[(side + 1) % 3]);
                    (to - from).normalized().rot90().dot(at - from)
                });
                let outside = outside.fold(f32::MIN, f32::max);
                self.add(x, y, (0.5 - outside).clamp(0.0, 1.0));
            }
        }
    }

    fn paint(&self, picture: &mut RgbaImage, colour: Color32) {
        let colour = [colour.r(), colour.g(), colour.b()].map(f32::from);
        for (index, share) in self
            .share
            .iter()
            .enumerate()
            .filter(|(_, share)| **share > 0.0)
        {
            let index = index as i64;
            let (x, y) = (
                index % self.width + self.left,
                index / self.width + self.top,
            );
            let pixel = picture.get_pixel_mut(x as u32, y as u32);
            let behind = f32::from(pixel.0[3]) / 255.0 * (1.0 - share);
            let all = share + behind;
            for (old, new) in pixel.0.iter_mut().zip(colour) {
                *old = ((new * share + f32::from(*old) * behind) / all).round() as u8;
            }
            pixel.0[3] = (all * 255.0).round() as u8;
        }
    }
}

/// The letters of a text, which only the thread of the window can lay out.
pub struct Letters(GrayImage);

/// What `make` needs for the texts among the marks, in their order.
pub fn letters(ctx: &Context, value: &Value) -> Vec<Letters> {
    let texts = value.marks.iter().filter(|mark| mark.tool == Tool::Text);
    texts.map(|mark| of_text(ctx, mark)).collect()
}

fn of_text(ctx: &Context, mark: &Mark) -> Letters {
    let wanted = mark.size * 7.0;
    let size = wanted.min(LETTERS);
    let points = ctx.pixels_per_point();
    let font = theme::bold(size / points);
    let letters = ctx.fonts_mut(|fonts| {
        let galley = fonts.layout_no_wrap(mark.text.clone(), font, Color32::WHITE);
        let atlas = fonts.image();
        let size = galley.size() * points;
        let mut made = GrayImage::new(size.x.ceil() as u32 + 2, size.y.ceil() as u32 + 2);
        for placed in &galley.rows {
            for glyph in &placed.row.glyphs {
                let place = glyph.uv_rect;
                let at = (placed.pos + glyph.pos.to_vec2() + place.offset).to_vec2() * points;
                let (left, top) = (at.x.round() as i64, at.y.round() as i64);
                for v in place.min[1]..place.max[1] {
                    for u in place.min[0]..place.max[0] {
                        let x = left + i64::from(u - place.min[0]);
                        let y = top + i64::from(v - place.min[1]);
                        let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
                            continue;
                        };
                        if let Some(pixel) = made.get_pixel_mut_checked(x, y) {
                            let share = atlas[(usize::from(u), usize::from(v))].a();
                            pixel.0[0] = pixel.0[0].max(share);
                        }
                    }
                }
            }
        }
        made
    });
    if wanted <= LETTERS {
        return Letters(letters);
    }
    let larger = |side: u32| (side as f32 * wanted / size).round().max(1.0) as u32;
    let (width, height) = letters.dimensions();
    let filter = FilterType::Triangle;
    Letters(imageops::resize(
        &letters,
        larger(width),
        larger(height),
        filter,
    ))
}

/// The same letters, a little wider on all sides, and how much.
fn wider(letters: &GrayImage, by: f32) -> (GrayImage, u32) {
    let space = by.ceil() as u32 + 1;
    let (width, height) = letters.dimensions();
    let mut made = GrayImage::new(width + 2 * space, height + 2 * space);
    let reach = space as i64;
    let is_inside = |x: i64, y: i64| {
        let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
            return false;
        };
        letters
            .get_pixel_checked(x, y)
            .is_some_and(|pixel| pixel.0[0] > 127)
    };
    for (x, y, _) in letters
        .enumerate_pixels()
        .filter(|(.., pixel)| pixel.0[0] > 127)
    {
        let (x, y) = (i64::from(x), i64::from(y));
        let sides = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let is_edge = sides.iter().any(|(a, b)| !is_inside(x + a, y + b));
        let reach = if is_edge { reach } else { 0 };
        for down in -reach..=reach {
            for across in -reach..=reach {
                let far = vec2(across as f32, down as f32).length();
                let share = ((by + 0.5 - far).clamp(0.0, 1.0) * 255.0) as u8;
                let (x, y) = (x + across + i64::from(space), y + down + i64::from(space));
                let pixel = made.get_pixel_mut(x as u32, y as u32);
                *pixel = Luma([pixel.0[0].max(share)]);
            }
        }
    }
    (made, space)
}

/// Puts letters at the place where they begin, upright in what the Human sees.
fn write(picture: &mut RgbaImage, mark: &Mark, letters: &GrayImage, space: u32, colour: Color32) {
    let (at, _) = mark.ends();
    let middle = letters.height() as f32 / 2.0;
    let turned = |x: f32, y: f32| {
        let (x, y) = (x - space as f32, y - middle);
        at + match mark.turn {
            0 => vec2(x, y),
            1 => vec2(y, -x),
            2 => vec2(-x, -y),
            _ => vec2(-y, x),
        }
    };
    let (width, height) = (letters.width() as f32, letters.height() as f32);
    let corners = [turned(0.0, 0.0), turned(width, height)];
    let mut cover = Cover::new(picture, &corners, 1.0);
    for (x, y, pixel) in letters
        .enumerate_pixels()
        .filter(|(.., pixel)| pixel.0[0] > 0)
    {
        let place = turned(x as f32 + 0.5, y as f32 + 0.5);
        let share = f32::from(pixel.0[0]) / 255.0;
        cover.add(place.x.floor() as i64, place.y.floor() as i64, share);
    }
    cover.paint(picture, colour);
}

fn draw(picture: &mut RgbaImage, mark: &Mark, letters: Option<&Letters>) {
    let (from, to) = mark.ends();
    let mut cover = Cover::new(picture, &mark.points, mark.size / 2.0 + 2.0);
    match mark.tool {
        Tool::Pen => {
            for pair in mark.points.windows(2) {
                cover.line(pair[0], pair[1], mark.size);
            }
        }
        Tool::Box => {
            let (right, left) = (pos2(to.x, from.y), pos2(from.x, to.y));
            for (a, b) in [(from, right), (right, to), (to, left), (left, from)] {
                cover.line(a, b, mark.size);
            }
        }
        Tool::Arrow => {
            let (end, head) = mark.arrow();
            cover = Cover::new(
                picture,
                &[from, to, head[1], head[2]],
                mark.size / 2.0 + 2.0,
            );
            cover.line(from, end, mark.size);
            if from != to {
                cover.triangle(head);
            }
        }
        Tool::Text => {
            if let Some(Letters(letters)) = letters {
                // A light line around it, so that it can be read on everything.
                let (light, space) = wider(letters, mark.size * 0.7);
                write(picture, mark, &light, space, Color32::WHITE);
                write(picture, mark, letters, 0, mark.colour);
            }
            return;
        }
        Tool::Crop => return,
    }
    cover.paint(picture, mark.colour);
}

/// The new picture, as the contents of a file.
pub fn make(
    base: &RgbaImage,
    value: &Value,
    letters: &[Letters],
    is_jpeg: bool,
) -> Result<Vec<u8>, image::ImageError> {
    let mut picture = base.clone();
    let mut letters = letters.iter();
    for mark in &value.marks {
        let letters = (mark.tool == Tool::Text).then(|| letters.next()).flatten();
        draw(&mut picture, mark, letters);
    }
    if let Some(part) = value.crop {
        let [left, top, width, height] =
            [part.left(), part.top(), part.width(), part.height()].map(|side| side as u32);
        picture = imageops::crop_imm(&picture, left, top, width, height).to_image();
    }
    picture = match value.turn {
        0 => picture,
        1 => imageops::rotate90(&picture),
        2 => imageops::rotate180(&picture),
        _ => imageops::rotate270(&picture),
    };
    let mut made = Cursor::new(Vec::new());
    if is_jpeg {
        let encoder = JpegEncoder::new_with_quality(&mut made, QUALITY);
        let picture = image::DynamicImage::from(picture).to_rgb8();
        picture.write_with_encoder(encoder)?;
    } else {
        picture.write_to(&mut made, ImageFormat::Png)?;
    }
    Ok(made.into_inner())
}

#[cfg(test)]
mod tests;
