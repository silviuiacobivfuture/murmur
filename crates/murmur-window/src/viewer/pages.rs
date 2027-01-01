//! The pages of a PDF, below each other. Another process draws each once it is near.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
};

use eframe::egui::{
    Color32, Context, Rect, Role, Sense, TextureHandle, Ui, Vec2, WidgetInfo, vec2,
};
use murmur_proto::Failure;
use murmur_view::ViewError;

use super::{
    picture::{self, Shown, texture},
    sheet::lost,
    source::{self, Private},
    stage::Manner,
    zoom::{Fit, Zoom},
};

const AT_ONCE: usize = 2;
const WIDEST: u32 = 2400;
/// A page that is changed.
const EDITED: u32 = 2000;
/// A point is 1/72 of an inch, and a pixel of a page 1/96.
const POINT: f32 = 96.0 / 72.0;
/// Sharper pages are drawn once the size stays for so long, in seconds.
const STAYS: f64 = 0.25;

#[derive(Default)]
struct Page {
    drawn: Option<(u32, TextureHandle)>,
    is_asked: bool,
    failure: Option<Failure>,
}

type Heard = (usize, u32, Result<TextureHandle, ViewError>);

pub struct Pages {
    pub zoom: Zoom,
    path: PathBuf,
    /// The file is there as long as its pages are.
    private: Option<Arc<Private>>,
    pages: Vec<Page>,
    /// The one in the middle of the stage, from 0.
    current: usize,
    /// The last size, and since when it stays.
    steady: (f32, f64),
    heard: Receiver<Heard>,
    tells: Sender<Heard>,
}

impl Pages {
    pub fn new(sizes: &[[f32; 2]], path: PathBuf, private: Option<Arc<Private>>) -> Self {
        let (tells, heard) = channel();
        let parts = sizes
            .iter()
            .map(|[width, height]| vec2(*width, *height) * POINT);
        let parts: Vec<Vec2> = parts.collect();
        Self {
            zoom: Zoom::new(Fit::Pages, parts),
            path,
            private,
            pages: sizes.iter().map(|_| Page::default()).collect(),
            current: 0,
            steady: (0.0, 0.0),
            heard,
            tells,
        }
    }

    pub fn place(&self) -> String {
        format!("{} of {}", self.current + 1, self.pages.len())
    }

    /// Draws the page that is looked at, for an editor. Its number is from 1.
    pub fn edit(
        &self,
    ) -> (
        usize,
        impl FnOnce(&Context) -> Result<Shown, ViewError> + Send + 'static,
    ) {
        let (path, private, number) = (self.path.clone(), self.private.clone(), self.current + 1);
        let make = move |ctx: &Context| {
            let picture = source::page(&path, number, EDITED)?;
            drop(private);
            Ok(Shown::new(ctx, Arc::new(picture)))
        };
        (number, make)
    }

    fn hear(&mut self) {
        while let Ok((index, width, result)) = self.heard.try_recv() {
            let Some(page) = self.pages.get_mut(index) else {
                continue;
            };
            page.is_asked = false;
            match result {
                Ok(texture) => page.drawn = Some((width, texture)),
                Err(error) => page.failure = Some(source::failure(&error)),
            }
        }
    }

    /// Asks for the pages that are near, the nearest first.
    fn tend(&mut self, ui: &Ui, near: &[(usize, f32)]) {
        let density = ui.ctx().pixels_per_point();
        let wanted =
            |width: f32| ((width * density / 200.0).ceil() as u32 * 200).clamp(200, WIDEST);
        let asked = self.pages.iter().filter(|page| page.is_asked).count();
        let mut needs: Vec<_> = near
            .iter()
            .map(|(index, width)| (*index, wanted(*width)))
            .filter(|(index, width)| {
                let page = &self.pages[*index];
                let is_sharp = page.drawn.as_ref().is_some_and(|(drawn, _)| drawn >= width);
                !is_sharp && !page.is_asked && page.failure.is_none()
            })
            .collect();
        needs.sort_by_key(|(index, _)| index.abs_diff(self.current));
        for (index, width) in needs.into_iter().take(AT_ONCE.saturating_sub(asked)) {
            self.pages[index].is_asked = true;
            let (path, private) = (self.path.clone(), self.private.clone());
            let (tells, ctx) = (self.tells.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let made = source::page(&path, index + 1, width);
                drop(private);
                let made = made.map(|picture| texture(&ctx, &picture));
                // Nobody hears it once the viewer shows something else.
                let _ = tells.send((index, width, made));
                ctx.request_repaint();
            });
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.hear();
        let now = ui.input(|input| input.time);
        let scale = self.zoom.now();
        if self.steady.0 != scale {
            self.steady = (scale, now);
        }
        let manner = Manner {
            drags: true,
            ..Manner::plain("Pages")
        };
        let pages = &self.pages;
        let (near, current, again) = self.zoom.show(ui, manner, |ui, places, seen| {
            let middle = seen.center().y;
            let current = places.iter().position(|place| place.bottom() >= middle);
            let around = seen.expand2(vec2(0.0, seen.height() * 0.6));
            let first = places.partition_point(|place| place.bottom() < around.top());
            let (mut near, mut again) = (Vec::new(), None);
            for (index, place) in places.iter().enumerate().skip(first) {
                if place.top() > around.bottom() {
                    break;
                }
                near.push((index, place.width()));
                if one(ui, index, &pages[index], *place) {
                    again = Some(index);
                }
            }
            let pointer = ui.input(|input| input.pointer.hover_pos());
            let is_over = pointer.is_some_and(|at| {
                seen.contains(at) && places.iter().any(|place| place.contains(at))
            });
            picture::hand(ui, is_over);
            (
                near,
                current.unwrap_or(places.len().saturating_sub(1)),
                again,
            )
        });
        self.current = current;
        if let Some(index) = again {
            self.pages[index].failure = None;
        }
        // What is far away takes no memory.
        for (index, page) in self.pages.iter_mut().enumerate() {
            if !near.iter().any(|(near, _)| *near == index) {
                (page.drawn, page.failure) = (None, None);
            }
        }
        let is_blank = near
            .iter()
            .any(|(index, _)| self.pages[*index].drawn.is_none());
        let waits = self.steady.1 + STAYS - now;
        if waits <= 0.0 || is_blank {
            self.tend(ui, &near);
        } else {
            let waits = std::time::Duration::from_secs_f64(waits + 0.01);
            ui.ctx().request_repaint_after(waits);
        }
    }
}

/// Returns whether the Human wants to try again.
fn one(ui: &mut Ui, index: usize, page: &Page, place: Rect) -> bool {
    let response = ui.interact(place, ui.scope_id().with(("page", index)), Sense::hover());
    let name = format!("Page {}", index + 1);
    let is_drawn = page.drawn.is_some();
    response.widget_info(|| WidgetInfo::labeled(Role::Image, is_drawn, &name));
    ui.painter().rect_filled(place, 0.0, Color32::WHITE);
    match (&page.drawn, &page.failure) {
        (Some((_, texture)), _) => picture::paint(ui, texture, place),
        (None, Some(failure)) => return lost(ui, place, failure, index),
        (None, None) => {}
    }
    false
}
