//! Values that the usual choices do not have, such as a volume of 45 or a quiet time from
//! 22:15. "Other" opens a field below the choices, and the command line takes the same.

use eframe::egui::Ui;
use murmur_proto::{QuietHours, SoundChange, SoundState};

use crate::{
    app::App,
    kit::{self, Button, Edited, Refused, ValueRow},
    overlays::length,
};

/// The last choice of a menu.
pub const OTHER: &str = "Other";
/// A forgotten pause would hide what the Human wants to know.
const MOST_PAUSE: u64 = 7 * 1440 * 60_000;

/// The field with the row `id`, while it is open. Returns what was saved.
fn field<T>(
    ui: &mut Ui,
    (id, name): (&str, &str),
    help: &str,
    read: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    if !kit::is_edited(ui, id) {
        return None;
    }
    let refused = || Refused {
        what: help.to_owned(),
        why: String::new(),
        instead: None,
    };
    let mut row = ValueRow::new(id, name, "");
    row.help = Some(help);
    match row.show(ui, |typed| read(typed).is_none().then(refused))? {
        Edited::Saved(typed) => read(&typed),
        Edited::Back => None,
    }
}

fn whole(typed: &str, most: u16) -> Option<u16> {
    let is_plain = !typed.is_empty() && typed.bytes().all(|byte| byte.is_ascii_digit());
    let number = typed.parse().ok().filter(|_| is_plain);
    number.filter(|number| *number <= most)
}

pub fn volume(ui: &mut Ui, id: &str, name: &str) -> Option<u8> {
    let help = "Write a number from 0 to 100. With 0, another machine plays.";
    let read = |typed: &str| whole(typed, 100).and_then(|number| number.try_into().ok());
    field(ui, (id, name), help, read)
}

pub fn distance(ui: &mut Ui, id: &str) -> Option<u16> {
    let help = "Write the number of points, such as 40.";
    field(ui, (id, "Distance in points"), help, |typed| {
        whole(typed, u16::MAX)
    })
}

const PAUSE: &str = "pause for";

pub fn open_pause(ui: &Ui) {
    kit::edit(ui, PAUSE, "");
}

pub fn pause(app: &mut App, ui: &mut Ui) {
    let help = "Write a time such as 90m, 3h or 2d. At most 7d.";
    let read = |typed: &str| {
        let (millis, _) = length::read(typed)?;
        (millis <= MOST_PAUSE).then_some(millis / 60_000)
    };
    if let Some(minutes) = field(ui, (PAUSE, "No sound for"), help, read) {
        app.pause_for(minutes);
    }
}

/// The button beside the two whole hours.
pub fn quiet_button(app: &App, ui: &mut Ui, hours: QuietHours) {
    let button = Button::new("Other times").named("Other quiet hours");
    if ui.add(button.blocked(app.model.blocked())).clicked() {
        kit::edit(ui, "quiet hours", &hours.to_string());
    }
}

pub fn quiet(app: &mut App, ui: &mut Ui, state: &SoundState) {
    let help = "Write two times, such as 22:15-07:00.";
    let hours = field(ui, ("quiet hours", "Quiet hours"), help, QuietHours::parse);
    if let Some(hours) = hours.filter(|hours| Some(*hours) != state.settings.quiet) {
        let done = format!("No sound in the quiet hours {hours}");
        app.set_sounds(SoundChange::Quiet { hours: Some(hours) }, done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_number_in_its_bounds_counts() {
        assert_eq!(whole("45", 100), Some(45));
        assert_eq!(whole("0", 100), Some(0));
        for wrong in ["", "101", "-3", "+3", "4.5", "70000", "loud"] {
            assert_eq!(whole(wrong, 100), None, "{wrong}");
        }
    }
}
