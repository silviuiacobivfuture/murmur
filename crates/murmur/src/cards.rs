//! `murmur cards`: shows murmur's own boxes and the card with the files on macOS and
//! Windows, where a window belongs to the main thread of a program. `murmur desktop`
//! starts it, and it ends with that.

use std::{process::Command as Process, sync::Arc, time::Instant};

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_desktop::overlay::{Bounds, CardOptions, Served, corner};
use murmur_proto::{Request, ScreenPlace, ScreenSettings, TransferAsk};
use murmur_window::{
    WindowError,
    cards::{self, Card, Cards, FONT},
    egui::{Pos2, Rect, Vec2, pos2},
};

use crate::{Outcome, companion, failure};

pub const NAME: &str = "cards";

struct Shown(Served);

impl Cards for Shown {
    fn now(&mut self, scale: f32) -> Option<Vec<Card>> {
        let layers = self.0.layers(scale, Instant::now())?.into_iter();
        let cards = layers.map(|layer| Card {
            place: layer.place,
            size: layer.size,
            pixels: layer.pixels,
        });
        Some(cards.collect())
    }

    fn away(&mut self, is_away: bool) {
        self.0.away(is_away);
    }

    fn pointer(&mut self, place: Option<ScreenPlace>) {
        self.0.pointer(place);
    }

    fn press(&mut self, place: ScreenPlace, at: (f32, f32)) {
        self.0.press(place, at, Instant::now());
    }

    fn corner(&self, place: ScreenPlace, size: Vec2, free: Rect, scale: f32) -> Pos2 {
        let bounds = Bounds {
            x: free.left(),
            y: free.top(),
            width: free.width(),
            height: free.height(),
        };
        let (x, y) = corner(place, (size.x, size.y), bounds, scale);
        pos2(x, y)
    }
}

pub async fn run(_: ArgMatches) -> Outcome {
    let broken = || failure(&WindowError::Open("its font could not be read".into()));
    let served = Served::start(FONT).ok_or_else(broken)?;
    let shown = cards::run(Shown(served));
    shown.map(|()| exit::OK).map_err(|error| failure(&error))
}

/// What the cards need from this program. `runtime` carries out what is pressed on them.
pub fn options(settings: ScreenSettings, runtime: tokio::runtime::Handle) -> CardOptions {
    CardOptions {
        font: FONT,
        settings,
        program: || {
            let mut process = Process::new(std::env::current_exe()?);
            process.arg(NAME).stderr(std::process::Stdio::null());
            Ok(process)
        },
        files: Arc::new(move |room: String, ask: TransferAsk| {
            runtime.spawn(async move {
                let request = Request::Transfers(ask);
                companion::show::ask(&room, &request).await;
            });
        }),
    }
}
