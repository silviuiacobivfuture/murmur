//! The rows of the first screen, each of which leads to a place in a room.

use eframe::egui::{Align, Color32, FontId, Id, Label, Layout, Ui, text::LayoutJob};
use murmur_core::Recipient;
use murmur_proto::{Event, InboxItem, Waiting};

use super::{conversations, home};
use crate::{
    app::App,
    icons,
    inbox::{answerer, key_of},
    kit::{self, Row},
    place::{MAX_RECENT, Spot},
    text::{self, plain_line},
    theme::{self, Palette, Tone},
    whose::Named,
};

const LEAST: f32 = 48.0;
/// The same for a finger.
const LEAST_SMALL: f32 = 52.0;
/// Above and below the contents of a row.
pub const PADDING: f32 = 6.0;
pub const SMALL_LINE: f32 = 16.0;
pub const LINE: f32 = 18.0;

/// Rows one below the other, without anything between them.
pub fn list(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        contents(ui);
    });
}

/// Returns whether it was chosen. It says why if its room cannot be shown
/// now.
pub fn row(
    app: &App,
    ui: &mut Ui,
    room: &str,
    line: &Row<'_>,
    contents: impl FnOnce(&mut Ui),
) -> bool {
    let reason = app.cannot_go(room);
    let line = Row {
        height: line.height.max(match theme::is_small(ui) {
            true => LEAST_SMALL,
            false => LEAST,
        }),
        bleed: kit::PADDING,
        ..*line
    };
    let response = kit::row(ui, &line, |ui| {
        if reason.is_some() {
            ui.set_opacity(0.6);
        }
        contents(ui);
    });
    match reason {
        Some(reason) => {
            kit::tip(response, reason);
            false
        }
        None => response.clicked(),
    }
}

/// Text of a few lines, and how high it is.
pub fn few_lines(
    ui: &Ui,
    text: String,
    font: FontId,
    color: Color32,
    width: f32,
) -> (LayoutJob, f32) {
    let mut job = LayoutJob::simple(text, font, color, width);
    job.wrap.max_rows = 2;
    let height = ui.painter().layout_job(job.clone()).size().y;
    (job, height)
}

/// The last places that are still there.
fn known(app: &App) -> Vec<Spot> {
    let is_known = |spot: &&Spot| match (&spot.who, app.is_here(&spot.room)) {
        (Some(who), true) => {
            let has_messages = app.model.sorted.thread(who).is_some();
            let is_there = app.model.recipients().contains(who);
            is_there || has_messages && !app.model.is_removed(who)
        }
        _ => app.rooms().iter().any(|room| room.id == spot.room),
    };
    app.recent.iter().filter(is_known).cloned().collect()
}

pub fn has_places(app: &App) -> bool {
    !known(app).is_empty()
}

/// Where the Human was last. On a small window one line has to do while something
/// waits.
pub fn places(app: &mut App, ui: &mut Ui, waiting: usize) {
    let known = known(app);
    if known.is_empty() {
        return;
    }
    let most = match theme::is_small(ui) && waiting > 0 {
        true => 1,
        false => MAX_RECENT,
    };
    kit::section_title(ui, "Continue", |_| {});
    let mut chosen = None;
    list(ui, |ui| {
        for spot in known.into_iter().take(most) {
            if place(app, ui, &spot) {
                chosen = Some(spot);
            }
        }
    });
    ui.add_space(home::AFTER);
    if let Some(spot) = chosen {
        app.go_to(ui.ctx(), spot);
    }
}

fn place(app: &App, ui: &mut Ui, spot: &Spot) -> bool {
    let is_here = app.is_here(&spot.room);
    let named = match &spot.who {
        Some(Recipient::Agent(agent)) => app.named_in(&spot.room, agent),
        Some(group) => only(group.to_string()),
        None => only(spot.view.name().to_owned()),
    };
    let title = named.words();
    let talk = match is_here {
        true => Some(&app.talk),
        false => app.elsewhere.get(&spot.room),
    };
    let mut about = Vec::new();
    if let Some(who) = &spot.who {
        let draft = talk.and_then(|talk| talk.drafts.get(who));
        if draft.is_some_and(|draft| !draft.is_empty()) {
            about.push("Draft".to_owned());
        }
    }
    if app.rooms().len() > 1 {
        about.push(app.room_called(&spot.room));
    }
    let about = about.join(" · ");
    let (glyph, tone) = match &spot.who {
        Some(who) if is_here || matches!(who, Recipient::Group(_)) => {
            conversations::glyph(app, who)
        }
        Some(_) => (icons::ROBOT, Tone::Plain),
        None => (spot.view.icon(), Tone::Plain),
    };
    let line = Row {
        id: Id::unique(("continue", &spot.room, &spot.who)),
        height: LEAST,
        selected: false,
        bleed: kit::PADDING,
        name: &format!("Continue with {title}, {about}"),
    };
    row(app, ui, &spot.room, &line, |ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
        kit::faint(ui, about);
    })
}

/// What is not on a machine.
fn only(title: String) -> Named {
    Named { title, place: None }
}

/// What an agent answered. Returns whether it was chosen.
pub fn answer(app: &App, ui: &mut Ui, entry: &InboxItem) -> bool {
    let (Waiting::Answer { item }, Some((Recipient::Agent(who), _))) =
        (&entry.what, answerer(app, entry))
    else {
        return false;
    };
    let Event::Answer(answer) = &item.event else {
        return false;
    };
    let named = match entry.is_of_router() {
        true => only("The router".into()),
        false => app.named_in(&entry.room, &who),
    };
    let whose = app.look_in(&entry.room, &who, None);
    let title = format!("{} answered you", named.words());
    let (said, name) = (plain_line(&answer.text, 240), &entry.room_name);
    let p = Palette::of(ui);
    let width = ui.available_width() - theme::ICON_LIST - 10.0;
    let (said, tall) = few_lines(ui, said, theme::regular(theme::SMALL), p.soft, width);
    let line = Row {
        id: Id::unique(("answer", key_of(entry))),
        height: LINE + tall + SMALL_LINE + 4.0 + 2.0 * PADDING,
        selected: false,
        bleed: kit::PADDING,
        name: &format!("{title}, {name}: {}", plain_line(&answer.text, 200)),
    };
    row(app, ui, &entry.room, &line, |ui| {
        kit::who_icon(ui, whose.whose, theme::ICON_LIST);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(PADDING);
            kit::line(ui, LINE, |ui| {
                let font = theme::medium(theme::BODY);
                kit::agent_name(ui, &named, font, "answered you");
            });
            ui.add(Label::new(said).wrap());
            kit::line(ui, SMALL_LINE, |ui| {
                home::whose(app, ui, entry);
                // Here it takes nothing from the name, which has little space.
                kit::right(ui, |ui| {
                    kit::faint(ui, text::when(item.timestamp.millis, text::now()));
                });
            });
        });
    })
}
