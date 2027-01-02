//! One line of the list: who it is, where, what it does now, and the last message.

use eframe::egui::{Align, Id, Layout, Response, Ui};
use murmur_core::{Address, Recipient};

use crate::{
    app::App,
    icons,
    kit::{self, Fact, Row, row},
    look::Look,
    moving, people, text,
    theme::{self, Palette, Tone},
    views::{map::WaitingAgents, other_side},
};

pub const HEIGHT: f32 = 72.0;
const ABOVE: f32 = 6.0;
const ICON: f32 = 18.0;
const SIGN: f32 = 14.0;

/// The last message in a few words, with who wrote it, or what is written and not sent.
fn preview(app: &App, with: &Recipient) -> Option<String> {
    let draft = app.talk.drafts.get(with).filter(|draft| !draft.is_empty());
    if let Some(draft) = draft {
        let words = match text::one_line(&draft.text, 80) {
            words if words.is_empty() => text::plural(draft.files.len() as u64, "file", "files"),
            words => words,
        };
        return Some(format!("Draft: {words}"));
    }
    let entry = app.model.sorted.thread(with)?.entries.last()?;
    let message = entry.message()?;
    let who = match app.model.names.author(&entry.item, message) {
        None => format!(
            "{}: ",
            people::author(&entry.item).unwrap_or_else(|| people::own_author(&entry.item))
        ),
        Some(author) if matches!(with, Recipient::Agent(here) if *here == author) => String::new(),
        Some(author) => format!("{}: ", app.model.words(&author)),
    };
    let body = match text::plain_line(&message.text, 80) {
        body if body.is_empty() => text::plural(message.attachments.len() as u64, "file", "files"),
        body => body,
    };
    let aside = match entry.subagent {
        Some(_) => "To a subagent: ",
        None => "",
    };
    Some(format!("{who}{aside}{body}"))
}

/// Where somebody is, then what it is for. The number says how many are never left out.
fn about(app: &App, with: &Recipient) -> (Vec<Fact>, usize) {
    let who = match with {
        Recipient::Agent(who) => who,
        Recipient::Group(name) => {
            let count = app.model.count_in(name) as u64;
            let count = text::plural(count, "agent", "agents");
            let mut all = other_side::place(app, with);
            all.push(Fact::word(count));
            let firm = all.len();
            return (all, firm);
        }
    };
    let owner = Fact::owner(&app.model.look_with(with));
    let mut all: Vec<_> = owner.into_iter().collect();
    all.extend([machine(app, who), other_side::room(app)]);
    let firm = all.len();
    if let Some(work) = app.model.work_of(who) {
        let mut roles: Vec<_> = work.roles.iter().map(|role| role.word()).collect();
        if app.model.is_lead(who) {
            roles.insert(0, "lead");
        }
        if !roles.is_empty() {
            all.push(Fact::word(text::sentence(roles.join(", "), &[])));
        }
        all.extend(work.project.iter().map(Fact::word));
    } else if app.model.is_lead(who) {
        all.push(Fact::word("Lead"));
    }
    (all, firm)
}

/// Its machine, with the name of the agent where the title does not tell two apart.
pub fn machine(app: &App, who: &Address) -> Fact {
    let machines = app.model.status.iter().flat_map(|status| &status.machines);
    let is_this = machines
        .into_iter()
        .any(|machine| machine.is_this && machine.name == who.machine);
    let named = app.model.named(who);
    let is_address = named.is_address();
    let place = named.place.filter(|place| place.agent.is_some());
    let word = match place {
        Some(place) if !is_address => place.words(),
        _ => who.machine.to_string(),
    };
    Fact::new(kit::machine_icon(is_this), word)
}

fn state(app: &App, waiting: &WaitingAgents, with: &Recipient) -> Look {
    let found = match with {
        Recipient::Agent(who) => app.model.agent(who),
        Recipient::Group(name) => {
            return Look {
                icon: icons::USERS_THREE,
                word: app.model.about_group(name).into(),
                tone: Tone::Plain,
            };
        }
    };
    match found {
        Some((machine, agent)) => other_side::state(app, waiting, machine, agent),
        None => Look {
            icon: icons::ROBOT,
            word: "Not known yet".into(),
            tone: Tone::Plain,
        },
    }
}

pub fn show(app: &App, ui: &mut Ui, with: &Recipient, waiting: &WaitingAgents) -> Response {
    let title = app.model.talk_title(with);
    let last = app.model.sorted.thread(with).and_then(|t| t.entries.last());
    let preview = preview(app, with);
    let is_open = app.talk.selected.as_ref() == Some(with);
    let is_read = is_open && app.is_split() && !app.talk.layout.is_away;
    let news = if is_read { 0 } else { app.unread(with).1 };
    let state = state(app, waiting, with);
    let (facts, firm) = about(app, with);
    let who = app.model.look_with(with);
    let mut name = format!("{title}, {with}");
    if let Some(person) = &who.person {
        name = format!("{name}, of {person}");
    }
    if news > 0 {
        name = format!("{name}, {news} new");
    }
    let line = Row {
        id: Id::unique(("conversation", with)),
        height: HEIGHT,
        selected: is_open,
        bleed: 0.0,
        name: &name,
    };
    let response = row(ui, &line, |ui| {
        kit::who_icon(ui, who.whose, ICON);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add_space(ABOVE);
            ui.horizontal(|ui| {
                kit::right(ui, |ui| {
                    if let Some(entry) = last {
                        let time = entry.item.timestamp.millis;
                        kit::faint(ui, text::when(time, text::now()));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let color = who.whose.color(&Palette::of(ui));
                        kit::text_in(ui, &title, theme::medium(theme::BODY), color);
                    });
                });
            });
            kit::facts(ui, &facts, firm);
            ui.horizontal(|ui| {
                kit::right(ui, |ui| {
                    if news > 0 {
                        let count = match news {
                            100.. => "99+".into(),
                            news => news.to_string(),
                        };
                        let p = Palette::of(ui);
                        kit::count(ui, &count, p.page, p.accent);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let is_group = matches!(with, Recipient::Group(_));
                        match preview {
                            Some(preview) if is_group => kit::faint(ui, preview),
                            preview => {
                                let (tone, font) = (state.tone, theme::medium(theme::SMALL));
                                kit::icon(ui, state.icon, SIGN, tone);
                                let word = kit::text(ui, &*state.word, font, Some(tone));
                                preview.map_or(word, |preview| {
                                    // Not a part of what the tooltip of a cut line says.
                                    kit::faint(ui, "·");
                                    kit::faint(ui, preview)
                                })
                            }
                        };
                    });
                });
            });
        });
    });
    kit::who_bar(ui, response.rect, who.whose);
    moving::chat_shown(ui, response.rect, with);
    let words: Vec<_> = facts.iter().map(|fact| fact.word.as_str()).collect();
    response.on_hover_text(format!("{name}\n{}\n{}", words.join(" · "), state.word))
}
