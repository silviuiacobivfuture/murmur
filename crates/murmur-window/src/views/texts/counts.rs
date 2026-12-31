//! What one agent really gets: all texts in the order in which they count, how long
//! they are together, and which one the editor shows.

use eframe::egui::{Pos2, Stroke, Ui, Vec2, vec2};
use murmur_core::Address;
use murmur_proto::{CONTEXT_BUDGET, ContextAsk, ContextOf, ContextPart, ContextRead};

use super::{doc, plain, sign};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Select},
    names,
    overlays::failure_lines,
    text,
    texts::{Tab, Telling, own},
    theme::{self, Palette, Tone},
    views::fields::setting,
};

/// The way from the first text to the last one is drawn here.
const WAY: f32 = 26.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    match app.text_reader() {
        None => {
            let none =
                "You have no agent in this room yet. Each new one gets the texts at its start.";
            kit::note(ui, none);
        }
        Some(who) => of_agent(app, ui, &who),
    }
    if app.texts.of != ContextOf::Global {
        return;
    }
    let blocked = app.model.blocked();
    let is_on = doc(app).info.as_ref().is_some_and(|info| info.subagents);
    let (about, word) = match is_on {
        true => (
            "They get the texts too. Each one costs the tokens again.",
            "Turn off",
        ),
        false => (
            "They do not get the texts. Their agent tells them what they need.",
            "Turn on",
        ),
    };
    let pressed = setting(ui, "Subagents", about, |ui| {
        let name = format!("Texts for subagents: {}", word.to_lowercase());
        ui.add(Button::new(word).named(&name).blocked(blocked))
            .clicked()
    });
    if pressed {
        let telling = Telling::Subagents(app.text_key(), !is_on);
        app.on_text(telling, ContextAsk::Subagents { on: !is_on });
    }
}

fn of_agent(app: &mut App, ui: &mut Ui, who: &Address) {
    choose(app, ui, who);
    let read = doc(app).read.clone();
    match read.filter(|(of, _)| of == who) {
        None => _ = kit::faint(ui, "Reading"),
        Some((_, Err(failure))) => failure_lines(ui, &failure),
        Some((_, Ok(read))) => layers(app, ui, who, &read),
    }
}

/// For a text of one agent there is nothing to choose.
fn choose(app: &mut App, ui: &mut Ui, who: &Address) {
    let title = app.model.title(who);
    let all: Vec<_> = app.model.status.as_ref().map_or_else(Vec::new, |status| {
        let all = own(status).into_iter();
        all.map(|(machine, agent)| names::address(machine, agent))
            .collect()
    });
    let options: Vec<_> = all
        .iter()
        .map(|one| (app.model.title(one), one.to_string()))
        .collect();
    let medium = theme::medium(theme::BODY);
    if matches!(app.texts.of, ContextOf::Agent(_)) {
        kit::controls(ui, |ui| {
            kit::text(ui, "What this agent gets", medium.clone(), None);
            kit::agent_name(ui, &app.model.named(who), medium, "");
        });
        return;
    }
    let chosen = setting(ui, "What this agent gets", "", |ui| {
        let select = Select {
            id: "text reader",
            name: &format!("Agent: {who}"),
            word: &title,
            blocked: None,
        };
        select.show(ui, &options, all.iter().position(|one| one == who))
    });
    if let Some(chosen) = chosen.and_then(|chosen| all.get(chosen)) {
        doc(app).reader = Some(chosen.clone());
        app.read_whole();
    }
}

fn layers(app: &mut App, ui: &mut Ui, who: &Address, read: &ContextRead) {
    // In the room of somebody else, the texts of one's own Human come later.
    let mut all = [
        ("global", "For all agents", ContextOf::Global),
        ("room", "For this room", ContextOf::Room),
        ("agent", "For this agent", ContextOf::Agent(who.clone())),
    ];
    if app.model.guest().is_some() {
        all.swap(0, 1);
    }
    let mut dots = Vec::new();
    let mut go = None;
    for (index, (key, title, of)) in all.into_iter().enumerate() {
        let part = read.parts.iter().find(|part| part.key == key);
        let top = ui.cursor().min;
        ui.horizontal_top(|ui| {
            ui.add_space(WAY);
            ui.vertical(|ui| {
                if layer(app, ui, (key, title), part, &of, index == 2) {
                    go = Some(of.clone());
                }
            });
        });
        dots.push((top, part.is_some(), app.texts.of == of));
    }
    way(ui, &dots);
    let total: usize = read
        .parts
        .iter()
        .map(|part| part.text.chars().count())
        .sum();
    let is_cut = read.parts.iter().any(|part| part.cut);
    let tone = if is_cut { Tone::Warn } else { Tone::Accent };
    kit::progress(ui, total as f32 / CONTEXT_BUDGET as f32, tone);
    kit::note(
        ui,
        match is_cut {
            true => "Together they are too long. murmur cuts the longest ones, and the agent can \
                     read them whole when it wants."
                .into(),
            false => {
                format!("Together {total} characters. About {CONTEXT_BUDGET} fit into one start.")
            }
        },
    );
    for note in &read.notes {
        sign(ui, icons::WARNING, Tone::Warn, &text::clean(note), true);
    }
    let order = "If two texts disagree, the lower one counts. What you tell the agent yourself \
                 comes before all of them. No text gives it a right.";
    kit::note(ui, order);
    if let Some(of) = go {
        app.open_text(of, Some(Tab::Text));
    }
}

/// One of the texts. Returns whether to open it in the editor.
fn layer(
    app: &mut App,
    ui: &mut Ui,
    (key, title): (&'static str, &str),
    part: Option<&ContextPart>,
    of: &ContextOf,
    is_last: bool,
) -> bool {
    let is_here = app.texts.of == *of;
    let is_open = doc(app).open == Some(key);
    let mut about = vec![match part {
        None => "Nothing written".into(),
        Some(part) => {
            let count = part.text.chars().count();
            format!("{count} characters{}", if part.cut { ", cut" } else { "" })
        }
    }];
    if is_here {
        about.push("open in the editor".into());
    }
    if is_last {
        about.push("counts most".into());
    }
    let lower = title.to_lowercase();
    let mut opens = false;
    setting(ui, title, &about.join(" · "), |ui| {
        if !is_here {
            let name = format!("Open the text {lower}");
            opens = ui.add(Button::new("Open").named(&name)).clicked();
        }
        if part.is_some() {
            let word = if is_open { "Hide" } else { "Read" };
            let name = format!("{word} the text {lower}");
            if ui.add(Button::new(word).named(&name)).clicked() {
                doc(app).open = (!is_open).then_some(key);
            }
        }
    });
    if let Some(part) = part.filter(|_| is_open) {
        kit::well(ui, |ui| plain(ui, &part.text));
    }
    opens
}

/// A dot for each text, and the way between them.
fn way(ui: &Ui, dots: &[(Pos2, bool, bool)]) {
    let p = Palette::of(ui);
    let middle = |top: &Pos2| *top + vec2(8.0, theme::control(ui) / 2.0);
    let painter = ui.painter();
    for pair in dots.windows(2) {
        let (from, to) = (middle(&pair[0].0), middle(&pair[1].0));
        let gap = Vec2::new(0.0, 10.0);
        painter.line_segment([from + gap, to - gap], Stroke::new(2.0, p.border));
    }
    for (top, is_there, is_here) in dots {
        let color = match (is_there, is_here) {
            (_, true) => p.accent,
            (true, _) => p.soft,
            (false, _) => p.border,
        };
        painter.circle_filled(middle(top), 6.0, color);
    }
}
