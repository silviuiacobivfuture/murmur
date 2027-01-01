//! Files of a message that is not sent yet, at two widths.

use std::sync::Arc;

use eframe::egui::{self, Color32, ColorImage, Event, Key};

use super::{Shots, open, support::chat};

pub fn all(shots: &Shots) {
    for (width, look, theme) in [
        (360.0, "light", egui::Theme::Light),
        (1120.0, "dark", egui::Theme::Dark),
    ] {
        let mut stage = open(Some(chat::chat()), (width, 740.0));
        stage.window.ctx.set_theme(theme);
        stage.ctrl(Key::N);
        stage.write(chat::WITH);
        stage.key(Key::Enter);
        stage.write("Why does the login look like this?");
        let pixel = |at: usize| {
            let (x, y) = ((at % 640) as u8, (at / 640 / 2) as u8);
            Color32::from_rgb(x, 90, 255 - y)
        };
        let picture = ColorImage::new([640, 360], (0..640 * 360).map(pixel).collect());
        stage.window.event(Event::PasteImage(Arc::new(picture)));
        stage.wait_for("Picture, 640 × 360");
        let folder = stage.folder.path().to_owned();
        std::fs::write(folder.join("login.log"), "one\ntwo\n").unwrap();
        std::fs::write(folder.join("empty.txt"), "").unwrap();
        let addresses = ["login.log", "empty.txt"];
        let addresses = addresses.map(|name| format!("file://{}", folder.join(name).display()));
        stage.window.event(Event::Paste(addresses.join("\n")));
        stage.wait_for("This file is empty");
        shots.save(&mut stage, &format!("given-{width}-{look}"));
        let long = "a line of a long log\n".repeat(1200);
        stage.window.event(Event::Paste(long));
        stage.wait_for("Put it in the message");
        shots.save(&mut stage, &format!("given-more-{width}-{look}"));
        stage.click_on("Open Picture");
        shots.save(&mut stage, &format!("given-large-{width}-{look}"));
    }
}
