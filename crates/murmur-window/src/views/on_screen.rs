//! What murmur shows on the screen of a machine by itself: who draws the notifications,
//! where they are, and the card with the progress of files. In the settings, and on the
//! page of each machine.

use eframe::egui::{Id, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use murmur_proto::{
    BoxStyle, Failure, LocalAsk, LocalPlace, LocalScreen, OnMonitor, Request, ScreenChange,
    ScreenPart, ScreenPlace, Spot,
};

use super::{
    machine::{ON_OFF, choice, row},
    typed,
};
use crate::{
    app::App,
    kit::{self, Button},
    machines::afar::Change,
    overlays::failure_lines,
    theme::{self, Palette},
};

/// A change, and the words for it once it is done.
pub type Asked = Option<(Request, &'static str)>;

/// What the program of this machine keeps, as far as it is known here.
pub enum Known {
    Asking,
    Failed(Box<Failure>),
    Is(Box<LocalPlace>),
}

/// Asks for it if nobody did.
pub fn of_this_machine(app: &mut App) -> Known {
    let machines = app.model.status.iter().flat_map(|status| &status.machines);
    let Some(id) = machines
        .into_iter()
        .find(|one| one.is_this)
        .map(|one| one.id)
    else {
        return Known::Asking;
    };
    let afar = app.gauges(id).map(|known| &known.afar);
    let failure = afar.and_then(|afar| afar.failure.clone());
    let settings = afar.and_then(|afar| afar.settings.as_ref());
    let problem = settings.and_then(|settings| settings.local_problem.clone());
    if let Some(failure) = failure.or(problem) {
        return Known::Failed(Box::new(failure));
    }
    if let Some(local) = settings.and_then(|settings| settings.local.clone()) {
        return Known::Is(Box::new(local));
    }
    if settings.is_none() && !afar.is_some_and(|afar| afar.is_busy) {
        app.look_settings(id);
    }
    Known::Asking
}

/// Shows a part of them, and carries out what the Human chose there.
pub fn part_of(
    app: &mut App,
    ui: &mut Ui,
    known: &Known,
    contents: impl FnOnce(&mut Ui, &LocalPlace) -> Asked,
) {
    let machines = app.model.status.iter().flat_map(|status| &status.machines);
    let this = machines.into_iter().find(|one| one.is_this);
    let Some((id, machine)) = this.map(|one| (one.id, one.name.clone())) else {
        return;
    };
    match known {
        Known::Asking => {
            kit::note(ui, "Asking the machine");
        }
        Known::Failed(failure) => {
            failure_lines(ui, failure);
            if ui.add(Button::new("Try again")).clicked() {
                app.look_settings(id);
            }
        }
        Known::Is(place) => {
            let asked = contents(ui, place).filter(|_| app.may_now());
            if let Some((request, done)) = asked {
                app.set_there(Change {
                    machine,
                    room: None,
                    request,
                    done,
                });
            }
        }
    }
}

/// Shows what an older murmur does not know.
pub fn of_screen(
    ui: &mut Ui,
    place: &LocalPlace,
    contents: impl FnOnce(&mut Ui, &LocalScreen) -> Asked,
) -> Asked {
    let Some(screen) = &place.screen else {
        kit::note(
            ui,
            "The murmur that runs there does not know this yet. Update it.",
        );
        return None;
    };
    contents(ui, screen)
}

fn change(change: ScreenChange, done: &'static str) -> Asked {
    Some((Request::Local(LocalAsk::Screen { change }), done))
}

/// Why this desktop cannot show cards, if it cannot.
pub fn problem(ui: &mut Ui, screen: &LocalScreen) {
    if let Some(problem) = &screen.problem {
        failure_lines(ui, problem);
    }
}

/// murmur's own boxes, or those of the system.
pub fn style(ui: &mut Ui, screen: &LocalScreen) -> Asked {
    let now = screen.settings.style;
    let options = [(BoxStyle::System, "System"), (BoxStyle::Murmur, "murmur")];
    let style = choice(ui, "Who shows the boxes", now.about(), &options, now)?;
    (style != now)
        .then(|| change(ScreenChange::Style { style }, "Boxes changed"))
        .flatten()
}

/// The card with the files on their way.
pub fn progress(ui: &mut Ui, screen: &LocalScreen) -> Asked {
    let name = "Card with the progress";
    let about = "Shows each file on its way, its speed, the time that is left, and Stop.";
    let now = screen.settings.progress;
    let on = choice(ui, name, about, &ON_OFF, now)?;
    (on != now)
        .then(|| change(ScreenChange::Progress { on }, "Progress of files changed"))
        .flatten()
}

/// Whether the key for paste does all of it.
pub fn paste(ui: &mut Ui, screen: &LocalScreen) -> Asked {
    let name = "Paste where the cursor is";
    let about =
        "The key for paste also pastes. If this is off, press Ctrl+V after it (Cmd+V on a Mac).";
    let now = screen.settings.paste;
    let on = choice(ui, name, about, &ON_OFF, now)?;
    (on != now)
        .then(|| change(ScreenChange::Paste { on }, "Paste changed"))
        .flatten()
}

/// Whether the keys of murmur go to the computer in a stream, and come from there.
pub fn streams(ui: &mut Ui, screen: &LocalScreen) -> Asked {
    let name = "Keys in a stream";
    let about = "When Moonlight shows another machine of yours, the keys of murmur work there.";
    let now = screen.settings.streams;
    let on = choice(ui, name, about, &ON_OFF, now)?;
    (on != now)
        .then(|| change(ScreenChange::Streams { on }, "Keys in a stream changed"))
        .flatten()
}

/// What the small badge at the pointer shows.
pub fn badge(ui: &mut Ui, now: &LocalPlace) -> Asked {
    let options = [
        ("off", "Off"),
        ("files", "Files"),
        ("clips", "Clips"),
        ("all", "All"),
    ];
    let name = "Badge beside the pointer";
    let about = "Shows what you copied on another machine.";
    let shows = choice(ui, name, about, &options, now.cursor.as_str())?.to_owned();
    let is_new = shows != now.cursor;
    is_new.then_some((Request::Local(LocalAsk::Cursor { shows }), "Badge changed"))
}

/// Both places, the sample, and the way back to the first places.
pub fn places(ui: &mut Ui, screen: &LocalScreen) -> Asked {
    let mut asked = None;
    for part in [ScreenPart::Boxes, ScreenPart::Progress] {
        ui.push_id(part_title(part), |ui| {
            asked = place(ui, screen, part).or(asked.take());
        });
    }
    let about = "Shows a sample at both places for a few seconds.";
    if row(ui, "See it on the screen", about, |ui| {
        ui.add(Button::new("Test").named("Test the places"))
            .clicked()
    }) {
        asked = Some((Request::Local(LocalAsk::TryScreen), "Samples shown"));
    }
    let first = murmur_proto::ScreenSettings::default();
    let now = &screen.settings;
    let is_first = (now.boxes, now.files) == (first.boxes, first.files);
    let about = "Boxes at the top right, and the card at the bottom right.";
    if !is_first
        && row(ui, "First places", about, |ui| {
            ui.add(Button::new("Reset").named("Reset the places"))
                .clicked()
        })
    {
        asked = change(ScreenChange::Reset, "Places reset");
    }
    asked
}

fn part_title(part: ScreenPart) -> &'static str {
    match part {
        ScreenPart::Boxes => "Notification boxes",
        ScreenPart::Progress => "Progress of files",
    }
}

fn place(ui: &mut Ui, screen: &LocalScreen, part: ScreenPart) -> Asked {
    let title = part_title(part);
    let now = screen.settings.place(part);
    ui.add_space(8.0);
    kit::text(ui, title, theme::medium(theme::BODY), None);
    if part == ScreenPart::Boxes && screen.settings.style == BoxStyle::System {
        kit::note(
            ui,
            "Your desktop places its own notifications. This counts for murmur's own boxes.",
        );
    }
    let mut new = now;
    if let Some(spot) = picture(ui, title, now.spot) {
        new.spot = spot;
    }
    kit::text(ui, now.spot.title(), theme::regular(theme::BODY), None);
    let options = [
        (OnMonitor::Pointer, "Where I work"),
        (OnMonitor::Main, "Main"),
    ];
    let about = "Counts if the machine has several screens.";
    if let Some(monitor) = choice(ui, "Screen", about, &options, now.monitor) {
        new.monitor = monitor;
    }
    let edges = edges(now.edge);
    let about = "How far it is from the edge.";
    let chosen = choice(ui, "Distance", about, &edges, Some(now.edge));
    let id = format!("distance {title}");
    match chosen {
        Some(Some(edge)) => new.edge = edge,
        Some(None) => kit::edit(ui, &id, &now.edge.to_string()),
        None => {}
    }
    if let Some(edge) = typed::distance(ui, &id) {
        new.edge = edge;
    }
    set(part, now, new)
}

fn set(part: ScreenPart, now: ScreenPlace, place: ScreenPlace) -> Asked {
    (now != place)
        .then(|| change(ScreenChange::Place { part, place }, "Place changed"))
        .flatten()
}

/// Three are enough to click. `None` is for any other number.
fn edges(now: u16) -> Vec<(Option<u16>, String)> {
    let usual = [(0, "None"), (24, "Small"), (80, "Large")];
    let mut all: Vec<_> = usual
        .map(|(edge, word)| (Some(edge), word.to_owned()))
        .into();
    if !all.iter().any(|(edge, _)| *edge == Some(now)) {
        all.push((Some(now), now.to_string()));
    }
    all.push((None, typed::OTHER.to_owned()));
    all
}

/// One of the nine fields. Large enough for a finger.
const FIELD: eframe::egui::Vec2 = vec2(76.0, 46.0);

/// A small picture of the screen. A press on one of its nine fields chooses that place. The
/// arrows go from one to the next.
fn picture(ui: &mut Ui, title: &str, now: Spot) -> Option<Spot> {
    let (whole, _) = ui.allocate_exact_size(FIELD * 3.0, Sense::hover());
    let palette = Palette::of(ui);
    let (line, soft, accent) = (palette.line, palette.soft, palette.accent);
    ui.painter()
        .rect_stroke(whole, 8.0, Stroke::new(1.5, soft), StrokeKind::Inside);
    let mut chosen = None;
    for spot in Spot::ALL {
        let (column, row) = spot.cell();
        let corner = whole.min + FIELD * vec2(f32::from(column), f32::from(row));
        let field = Rect::from_min_size(corner, FIELD);
        let id = Id::unique(("place on the screen", title, spot.as_str()));
        let response = ui.interact(field, id, Sense::click());
        let is_now = spot == now;
        let name = format!("{title}: {}", spot.title());
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_now, &name));
        // The mark is at the edge that the cards hold on to.
        let size = vec2(34.0, 12.0);
        let along = |cell: u8, from: f32, to: f32| match cell {
            0 => from,
            1 => (from + to) / 2.0,
            _ => to,
        };
        let inner = field.shrink2(vec2(10.0, 10.0) + size / 2.0);
        let center = pos2(
            along(column, inner.left(), inner.right()),
            along(row, inner.top(), inner.bottom()),
        );
        let mark = Rect::from_center_size(center, size);
        let painter = ui.painter();
        if is_now {
            painter.rect_filled(mark, 3.0, accent);
        } else {
            let color = if response.hovered() { soft } else { line };
            painter.rect_stroke(mark, 3.0, Stroke::new(1.0, color), StrokeKind::Inside);
        }
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if response.has_focus() {
            let ring = Stroke::new(2.0, accent);
            painter.rect_stroke(field.shrink(2.0), 6.0, ring, StrokeKind::Inside);
        }
        if response.on_hover_text(spot.title()).clicked() && !is_now {
            chosen = Some(spot);
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_distance_of_the_command_is_shown_as_well() {
        assert_eq!(edges(24).len(), 4);
        assert_eq!(edges(33).get(3), Some(&(Some(33), "33".to_owned())));
    }

    #[test]
    fn only_a_new_place_is_sent() {
        let now = murmur_proto::ScreenSettings::default().boxes;
        assert!(set(ScreenPart::Boxes, now, now).is_none());
        let left = ScreenPlace {
            spot: Spot::Left,
            ..now
        };
        assert!(set(ScreenPart::Boxes, now, left).is_some());
    }
}
