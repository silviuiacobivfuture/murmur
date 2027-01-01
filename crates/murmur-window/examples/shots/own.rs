//! The murmur password and the machines of the Human, named and sized as the pictures of
//! the page, for a comparison with it.

use eframe::egui::{self, Key};
use murmur_proto::Status;

use super::{
    Shots, open,
    support::{data::PASSWORD, own, people, stage::Stage},
};

const HOURS: u64 = 60 * 60 * 1000;

fn worries(status: &mut Status) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = u64::try_from(now.unwrap().as_millis()).unwrap();
    own::worries(status, now + 20 * HOURS);
}

pub fn all(shots: &Shots) {
    for (width, height) in [
        (360.0, 780.0),
        (390.0, 844.0),
        (430.0, 932.0),
        (1280.0, 800.0),
    ] {
        for (theme, look) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let stage = |fill: fn(&mut Status)| {
                let mut state = people::shared();
                fill(&mut state.status);
                let stage = open(Some(state), (width, height));
                stage.window.ctx.set_theme(theme);
                stage
            };
            let save = |stage: &mut Stage, name: &str| {
                shots.save(stage, &format!("own-{name}-{width}-{look}"));
            };
            let settings = |stage: &mut Stage| {
                stage.setting("Access");
                stage.reach("Password and machines");
            };
            let mut one = stage(worries);
            save(&mut one, "home");
            settings(&mut one);
            save(&mut one, "worries");
            one.reach("Enter it");
            save(&mut one, "login");
            let mut one = stage(own::calm);
            settings(&mut one);
            save(&mut one, "calm");
            one.reach("Change the password, or log out");
            save(&mut one, "menu");
            one.key(Key::Escape);
            one.reach("Remove laptop everywhere");
            save(&mut one, "remove");
            one.write("guess");
            one.key(Key::Enter);
            save(&mut one, "wrong");
            one.write(PASSWORD);
            one.key(Key::Enter);
            save(&mut one, "gone");
            one.click("Close");
            one.reach("Find my other machines");
            save(&mut one, "find");
            one.key(Key::Escape);
            one.reach("Choose the rooms of this machine");
            save(&mut one, "rooms");
            one.key(Key::Escape);
            one.act("Change the password, or log out", "Forgot the password");
            save(&mut one, "forgot");
        }
    }
}
