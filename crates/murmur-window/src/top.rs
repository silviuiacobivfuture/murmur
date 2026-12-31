//! The one line above every view: what is wrong or waits, the most urgent first,
//! and how much there is in all. Everything about it is where the line leads.

use eframe::egui::{Align, Id, Layout, Ui};
use murmur_proto::{Ask, EntryId, Event, InboxItem, Waiting};

use crate::{
    app::{App, View},
    icons, keys,
    kit::{self, Row},
    model::Connection,
    overlays::{Overlay, problem::Problem},
    text,
    theme::{self, Palette, Tone},
    views::{
        changes, dialogs, roles, takeovers, tasks, updates,
        waiting::{is_answering, writer},
    },
};

enum Leads {
    Offline,
    Problem,
    Takeover(EntryId),
    Waiting,
    Machines,
}

struct Thing {
    glyph: &'static str,
    tone: Tone,
    text: String,
    leads: Leads,
}

/// All of it, the most urgent first.
fn things(app: &App) -> Vec<Thing> {
    let mut all = Vec::new();
    let mut add = |glyph, tone, text, leads| {
        all.push(Thing {
            glyph,
            tone,
            text,
            leads,
        });
    };
    let is_offline = matches!(app.model.connection, Connection::Offline(_));
    if is_offline && app.model.status.is_some() {
        let seen = text::when(app.model.seen, text::now());
        let text = format!("Not connected. You see how it was {seen}");
        add(icons::PLUGS, Tone::Bad, text, Leads::Offline);
    }
    for problem in &app.notices.problems {
        let title = problem.title.clone();
        add(icons::WARNING_CIRCLE, Tone::Bad, title, Leads::Problem);
    }
    for (id, title) in takeovers::open(app) {
        let glyph = icons::ARROWS_LEFT_RIGHT;
        add(glyph, Tone::Warn, title, Leads::Takeover(id));
    }
    // Home lists it, and the panes of herdr show it.
    if app.view != View::Home && !app.herdr.is_open {
        let open = app.inbox.open();
        for entry in open.iter().filter(|entry| is_open(app, entry)) {
            let mut text = title(app, entry);
            if app.rooms().len() > 1 {
                text = format!("{text} · {}", entry.room_name);
            }
            add(glyph(entry), Tone::Warn, text, Leads::Waiting);
        }
    }
    if let Some(text) = app.model.status.as_deref().and_then(roles::stand_in) {
        add(icons::DESKTOP, Tone::Warn, text, Leads::Machines);
    }
    all
}

/// Shows nothing if all is well.
pub fn show(app: &mut App, ui: &mut Ui) {
    let all = things(app);
    let Some(first) = all.first() else {
        return;
    };
    let count = (all.len() > 1).then(|| app.inbox.at_least(all.len()));
    let label = match first.leads {
        Leads::Offline => "Why",
        _ => "Look at it",
    };
    let end = if first.text.ends_with('?') { "" } else { "." };
    let mut name = format!("{}{end} {label}", first.text);
    if let Some(count) = &count {
        name = format!("{name}. {count} in all");
    }
    let line = Row {
        id: Id::unique("top line"),
        height: theme::pressable(ui, 40.0),
        selected: false,
        bleed: kit::PADDING,
        name: &name,
    };
    let response = kit::row(ui, &line, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        kit::icon(ui, first.glyph, theme::ICON_LIST, first.tone);
        let font = theme::medium(theme::BODY);
        kit::right(ui, |ui| {
            kit::text(ui, label, font.clone(), Some(Tone::Accent));
            if let Some(count) = &count {
                let color = Palette::of(ui).tone(first.tone);
                kit::text_in(ui, count, theme::bold(theme::SMALL), color);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, text::one_line(&first.text, 300), font, None);
            });
        });
    });
    if !kit::tip(response, &first.text).clicked() {
        return;
    }
    match first.leads {
        Leads::Offline => app.overlay = Some(Overlay::Problem(Problem::Offline)),
        Leads::Problem => app.overlay = Some(Overlay::Problem(Problem::Shown)),
        Leads::Takeover(id) => app.overlay = Some(Overlay::Takeover(id)),
        Leads::Waiting => {
            keys::open_waiting(app, ui.ctx());
        }
        Leads::Machines => app.open_section(ui.ctx(), "people"),
    }
}

fn is_open(app: &App, entry: &InboxItem) -> bool {
    match &entry.what {
        Waiting::Approval { item } => !is_answering(app, &entry.room, item),
        _ => true,
    }
}

fn glyph(entry: &InboxItem) -> &'static str {
    match &entry.what {
        Waiting::Versions { .. } => icons::ARROWS_CLOCKWISE,
        Waiting::Dialog { item } => match &item.event {
            Event::Dialog(dialog) if matches!(dialog.ask, Ask::Permission(_)) => {
                icons::SHIELD_CHECK
            }
            _ => icons::BELL_RINGING,
        },
        _ => icons::BELL_RINGING,
    }
}

/// What waits, in a few words.
pub fn title(app: &App, entry: &InboxItem) -> String {
    let room = &entry.room;
    match &entry.what {
        Waiting::Approval { item } => {
            crate::threads::message(item).map_or_else(String::new, |message| {
                let to = app.names_in(room).receiver(message);
                let from = writer(app, room, item, message);
                format!("Allow {from} to message {}?", app.words_in(room, &to))
            })
        }
        Waiting::Leaderless { agent, .. } => {
            let agent = app.words_in(room, agent);
            format!("The lead {agent} is away")
        }
        Waiting::Question { item } => match &item.event {
            Event::Question(question) => {
                let from = app.names_in(room).asker(item, &question.from);
                format!("{} asks you", app.words_in(room, &from))
            }
            _ => String::new(),
        },
        Waiting::Dialog { item } => match &item.event {
            Event::Dialog(dialog) => dialogs::title(app, room, item, dialog),
            _ => String::new(),
        },
        Waiting::Change { change } => changes::wisher_in(app, room, change),
        Waiting::Task { task, wish } => tasks::title(task, *wish),
        Waiting::Context { proposal } => match (&proposal.answer, &proposal.human) {
            (Some(_), _) => "Your proposal for a text has an answer".into(),
            (None, Some(human)) => format!("{human} proposes a text for one of your agents"),
            (None, None) => "One of your agents proposes a text".into(),
        },
        Waiting::Versions { versions } => updates::title(versions),
        Waiting::Update { notice } => format!("murmur {} is there", notice.release.version),
        Waiting::Answer { .. } | Waiting::Role { .. } => String::new(),
    }
}
