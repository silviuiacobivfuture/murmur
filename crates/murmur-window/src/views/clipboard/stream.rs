//! Which keys work in a stream of Moonlight, as the Clipboard shows it.

use std::{
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use eframe::egui::Ui;

use crate::kit;

/// The Human may change Moonlight while the window is open.
const AGAIN: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Stream {
    about: Option<String>,
    looked: Option<Instant>,
    /// Another program may have to be asked, so the window does not wait.
    answer: Option<Receiver<Option<String>>>,
}

impl Stream {
    pub(super) fn show(&mut self, ui: &mut Ui, look: fn() -> Option<String>) {
        if let Some(about) = self.answer.as_ref().and_then(|it| it.try_recv().ok()) {
            (self.about, self.answer) = (about, None);
        }
        if self.looked.is_none_or(|at| at.elapsed() > AGAIN) {
            self.looked = Some(Instant::now());
            let (send, answer) = mpsc::channel();
            self.answer = Some(answer);
            let context = ui.ctx().clone();
            thread::spawn(move || {
                // The window may have closed meanwhile.
                let _ = send.send(look());
                context.request_repaint();
            });
        }
        if let Some(about) = &self.about {
            kit::note(ui, about);
        }
    }
}
