//! The one line above every view: what is wrong or waits, the most urgent first,
//! and how much more waits for an answer. Everything about it is where the line leads.

mod problem_line;

use eframe::egui::{Align, Id, Layout, Ui, Vec2};
use murmur_proto::{Event, InboxItem, PhoneId, Waiting};

use crate::{
    app::{App, View},
    icons,
    inbox::{self, key_of},
    keys,
    kit::{self, Button, Row},
    model::Connection,
    overlays::{Overlay, problem::Problem},
    text,
    theme::{self, Tone},
    views::limits,
    views::{
        changes, dialogs, serving,
        signs::Sign,
        tasks, updates,
        waiting::{is_answering, writer},
    },
};

const HEIGHT: f32 = 40.0;

enum Leads {
    Offline,
    Waiting(inbox::Key),
    Device(PhoneId),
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
    // The Inbox has the cards. The panes of herdr show what its agents wait for.
    if app.view != View::Home || !app.has_view() {
        let open = app.inbox.open();
        let open = open.iter().filter(|_| !app.herdr.is_open);
        for entry in open.filter(|entry| is_open(app, entry)) {
            let mut text = title(app, entry);
            if app.rooms().len() > 1 {
                text = format!("{text} · {}", entry.room_name);
            }
            add(
                glyph(entry),
                Tone::Warn,
                text,
                Leads::Waiting(key_of(entry)),
            );
        }
    }
    // Somebody knows the password, so it is said on every view.
    let status = app.model.status.as_deref();
    for one in status.map_or(&[][..], serving::new_devices) {
        let text = serving::device_title(one);
        add(
            icons::DEVICE_MOBILE,
            Tone::Warn,
            text,
            Leads::Device(one.device),
        );
    }
    all
}

/// Shows nothing if all is well.
pub fn show(app: &mut App, ui: &mut Ui) {
    let all = things(app);
    let problems = app.notices.problems.len();
    let is_offline = matches!(all.first(), Some(first) if matches!(first.leads, Leads::Offline));
    let waiting = all
        .iter()
        .filter(|one| matches!(one.leads, Leads::Waiting(_)));
    let waiting = waiting.count();
    // Without the daemon nothing else can be right.
    match problems > 0 && !is_offline {
        true => {
            let rest = rest(app, ui, waiting, false);
            problem_line::fault(app, ui, rest);
        }
        false => most_urgent(app, ui, &all, waiting),
    }
    // They can last for days, so they are beside what waits and hide nothing.
    problem_line::warnings(app, ui);
}

/// What else waits. On a phone the words need the room, and the tab below has the number.
fn rest(app: &App, ui: &Ui, count: usize, is_more: bool) -> Option<String> {
    let has_place = !theme::is_small(ui);
    let more = if is_more { "more " } else { "" };
    (count > 0 && has_place).then(|| format!("{} {more}in the Inbox", app.inbox.at_least(count)))
}

fn most_urgent(app: &mut App, ui: &mut Ui, all: &[Thing], waiting: usize) {
    let Some(first) = all.first() else {
        return;
    };
    let is_answer = matches!(first.leads, Leads::Waiting(_));
    let Some(rest) = rest(app, ui, waiting - usize::from(is_answer), is_answer) else {
        return line(app, ui, first);
    };
    let size = Vec2::new(ui.available_width(), theme::pressable(ui, HEIGHT));
    let beside = Layout::right_to_left(Align::Center);
    ui.allocate_ui_with_layout(size, beside, |ui| {
        if ui.add(Button::new(&rest).small()).clicked() {
            app.go(View::Home);
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            line(app, ui, first)
        });
    });
}

fn line(app: &mut App, ui: &mut Ui, first: &Thing) {
    let label = match first.leads {
        Leads::Offline => "Why",
        Leads::Waiting(_) => "Answer",
        Leads::Device(_) => "Look at it",
    };
    let end = if first.text.ends_with('?') { "" } else { "." };
    let name = format!("{}{end} {label}", first.text);
    let line = Row {
        id: Id::unique("top line"),
        height: theme::pressable(ui, HEIGHT),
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
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, text::one_line(&first.text, 300), font, None);
            });
        });
    });
    if !kit::tip(response, &first.text).clicked() {
        return;
    }
    match &first.leads {
        Leads::Offline => app.overlay = Some(Overlay::Problem(Problem::Offline)),
        Leads::Waiting(key) => keys::open_card(app, Some(key.clone())),
        Leads::Device(device) => app.overlay = Some(Overlay::Device(*device)),
    }
}

fn is_open(app: &App, entry: &InboxItem) -> bool {
    match &entry.what {
        Waiting::Approval { item } => !is_answering(app, &entry.room, item),
        _ => true,
    }
}

fn glyph(entry: &InboxItem) -> &'static str {
    Sign::of(&entry.what).look().0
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
        Waiting::Leaderless { removed: true, .. } => "This room has no lead".into(),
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
        Waiting::Wish { wish } => {
            let who = crate::share::words::person(wish.person.as_ref());
            format!("{who} asks you for an agent")
        }
        Waiting::Knock { knock } => format!("{} on your net asks you", knock.name),
        Waiting::Limit { .. } | Waiting::Rule { .. } => limits::title(app, room, entry),
        Waiting::NetAnswer { .. } => "Somebody on your net answered".into(),
        Waiting::Versions { versions } => updates::title(versions),
        Waiting::Update { notice } => format!("murmur {} is there", notice.release.version),
        Waiting::Answer { .. } | Waiting::Role { .. } => String::new(),
    }
}
