//! Sharing a room: how an owner gives and ends access, and what a guest sees at each level.

use eframe::egui::{self, Key};
use egui_kittest::kittest::Queryable;
use murmur_proto::{Danger, GuestAnswer, ShareLevel, ShareRefusal, SharedState};

use super::{
    Shots, open,
    support::{State, data, shares, stage::Stage},
};

const SIZES: [(f32, f32); 2] = [(1280.0, 900.0), (360.0, 780.0)];

struct Set<'a> {
    shots: &'a Shots,
    size: (f32, f32),
    theme: egui::Theme,
}

impl Set<'_> {
    fn stage(&self, state: State) -> Stage {
        self.tall(state, self.size.1)
    }

    fn tall(&self, state: State, height: f32) -> Stage {
        let mut stage = open(Some(state), (self.size.0, height));
        stage.window.ctx.set_theme(self.theme);
        stage.settle();
        stage
    }

    fn save(&self, stage: &mut Stage, name: &str) {
        let look = match self.theme {
            egui::Theme::Dark => "dark",
            egui::Theme::Light => "light",
        };
        self.shots
            .save(stage, &format!("{name}-{}-{look}", self.size.0));
    }

    fn owner(&self) {
        let mut stage = self.tall(shares::owner(Some(ShareLevel::Full)), 1_500.0);
        self.save(&mut stage, "01-owner-inbox");
        people(&mut stage);
        self.save(&mut stage, "02-owner-people");
        stage.reach("End the access of bob");
        self.save(&mut stage, "03-owner-end");
        let mut stage = self.stage(shares::owner(None));
        people(&mut stage);
        self.save(&mut stage, "04-people");
        stage.reach("Share this room");
        self.save(&mut stage, "05-give-who");
        stage.tick("bob");
        stage.click("Next");
        stage.tick("desk");
        stage.tick("Full access");
        self.save(&mut stage, "06-give-what");
        stage.click("Next");
        self.save(&mut stage, "07-give-time");
        stage.click("Next");
        self.save(&mut stage, "08-give-last");
        stage.write("bob");
        stage.key(Key::Enter);
        stage.write("wrong");
        stage.key(Key::Enter);
        self.save(&mut stage, "09-give-refused");
        stage.write(data::PASSWORD);
        stage.key(Key::Enter);
        self.save(&mut stage, "10-given");
    }

    fn guest(&self) {
        for (name, level) in [
            ("view", ShareLevel::View),
            ("answer", ShareLevel::Answer),
            ("full", ShareLevel::Full),
        ] {
            let mut stage = self.tall(shares::guest(level), 2_600.0);
            self.save(&mut stage, &format!("20-inbox-{name}"));
            room(&mut stage);
            self.save(&mut stage, &format!("21-room-{name}"));
            let mut stage = self.stage(shares::guest(level));
            room(&mut stage);
            stage.reach("Open docs, ");
            self.save(&mut stage, &format!("22-agent-{name}"));
        }
        let mut stage = self.stage(shares::guest(ShareLevel::Full));
        stage.view("Chats");
        self.save(&mut stage, "23-chats");
        stage.view("Rooms");
        self.save(&mut stage, "24-rooms");
        room(&mut stage);
        stage.reach("Open docs, ");
        stage.reach("More for docs@laptop");
        self.save(&mut stage, "25-menu");
        stage.click("Change the policy");
        self.save(&mut stage, "26-policy");
        stage.click_on("Auto");
        self.save(&mut stage, "27-owner-must");
        stage.reach("More for docs@laptop");
        stage.click("Remove from the room");
        self.save(&mut stage, "28-remove");
    }

    fn states(&self) {
        let mut state = shares::guest(ShareLevel::Answer);
        shares::veil(&mut state);
        let mut stage = self.stage(state);
        self.save(&mut stage, "29-veiled-inbox");
        room(&mut stage);
        self.save(&mut stage, "29-veiled-room");
        let mut state = shares::guest(ShareLevel::Answer);
        shares::from_dan(&mut state);
        let mut stage = self.tall(state, 1_500.0);
        self.save(&mut stage, "29-own-message");
        let mut state = shares::guest(ShareLevel::Full);
        state.elsewhere[0].1.shares.views[0].state = SharedState::Away;
        let mut stage = self.stage(state);
        room(&mut stage);
        self.save(&mut stage, "30-away");
        let mut state = shares::guest(ShareLevel::Full);
        state.elsewhere[0].1.shares.got[0].trusted = vec![Danger::LooserPolicy];
        let mut stage = self.stage(state);
        room(&mut stage);
        stage.reach("Open docs, ");
        let field = "Message to docs@laptop, for ann";
        stage.window.get_by_label(field).click();
        stage.settle();
        stage.write("Put the list for Switzerland on the page, please.");
        self.save(&mut stage, "31-writing");
        let refused = GuestAnswer::Refused(ShareRefusal::Level(ShareLevel::Full));
        stage.daemon.as_ref().unwrap().change(|state| {
            state.elsewhere[0].1.shares.answer = Some(refused);
        });
        stage.key(Key::Enter);
        self.save(&mut stage, "32-refused");
        stage.daemon.as_ref().unwrap().change(|state| {
            state.elsewhere[0].1.shares = Default::default();
        });
        stage.wait_for("Access ended");
        self.save(&mut stage, "33-ended");
        stage.view("Inbox");
        self.save(&mut stage, "34-ended-inbox");
    }
}

fn people(stage: &mut Stage) {
    stage.view("Rooms");
    stage.reach("Open home, ");
    stage.reach("Open People: ");
}

fn room(stage: &mut Stage) {
    stage.view("Rooms");
    stage.reach("Open the Room of ann, ");
}

pub fn all(shots: &Shots) {
    for size in SIZES {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let set = Set { shots, size, theme };
            set.owner();
            set.guest();
            set.states();
        }
    }
}
