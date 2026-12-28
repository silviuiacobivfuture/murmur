//! Goes to any agent in any workspace, with filters by state.

use std::{collections::HashMap, ops::Range};

use eframe::egui::{
    EventFilter, Id, Key, Modifiers, Rect, Role, Sense, Ui, UiBuilder, WidgetInfo, vec2,
};

use super::{
    dialogs::title,
    look::{self, LINE},
    parts::{bit, row, rows, say, takes_slash, word, write, write_right},
    states::{Agent, SpaceInfo, State, of_space},
};
use crate::{
    app::App,
    kit::{self, Field},
    overlays::Next,
    text::{one_line, plural},
    theme::{self, Palette},
};

const FILTERS: [(Option<State>, Key, &str); 5] = [
    (None, Key::A, "all"),
    (Some(State::Blocked), Key::B, "blocked"),
    (Some(State::Working), Key::W, "working"),
    (Some(State::Idle), Key::I, "idle"),
    (Some(State::Done), Key::D, "done"),
];

#[derive(Default)]
pub struct Goto {
    query: String,
    filter: Option<State>,
    /// The session and the address of the one that Enter opens.
    chosen: Option<(String, murmur_core::Address)>,
    is_open: bool,
}

/// A line of the list: a workspace, or an agent and whether it is the last one
/// there. Agents are numbered by their place among those found.
enum Line {
    Space(usize),
    Agent(usize, bool),
}

impl Goto {
    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if title(ui, "Go to") {
            return Next::Close;
        }
        let list = Id::unique("herdr goto");
        let all = app.herdr.agents.clone();
        let spaces = app.all_spaces();
        let is_search = app.typing;
        if !std::mem::replace(&mut self.is_open, true) {
            ui.memory_mut(|memory| memory.request_focus(list));
        }
        if !is_search {
            self.filter_keys(ui, list);
        } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            // The first Escape only leaves the search.
            ui.memory_mut(|memory| memory.request_focus(list));
        }
        let found = self.found(&all, &spaces);
        let now = self.place(app, &found);
        let next = self.moved(ui, is_search, &found, now);
        let is_moved = next != now;
        if let Some(agent) = found.get(next).filter(|_| is_moved) {
            self.chosen = Some((agent.session.clone(), agent.who.clone()));
        }
        let mut goes = (ui.input(|input| input.key_pressed(Key::Enter))).then_some(next);
        self.search(ui, found.len());
        let p = Palette::of(ui);
        if found.is_empty() {
            kit::faint(ui, "No matching agents");
        }
        let clicked = Shown {
            app,
            all: &all,
            spaces: &spaces,
            found: &found,
            chosen: next,
        }
        .list(ui, list, is_moved);
        goes = clicked.or(goes);
        if let Some(agent) = found.get(next) {
            kit::divider(ui);
            let activity = match one_line(&agent.activity, 200) {
                text if text.is_empty() => agent.state.word().to_owned(),
                text => text,
            };
            let folder = match one_line(&agent.folder, 200) {
                text if text.is_empty() => "no folder".to_owned(),
                text => text,
            };
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (text, color) in [
                    (activity, p.text),
                    (format!("{} · {folder}", agent.who), p.faint),
                ] {
                    let (_, place) = ui.allocate_space(vec2(ui.available_width(), LINE));
                    say(ui, place, &[bit(text, color)]);
                }
            });
        }
        if !theme::is_small(ui) {
            let keys = "↑↓/j/k rows · ←→ workspace · / search · a/b/w/i/d filter · enter open · \
                        esc close";
            kit::details(ui, keys);
        }
        match goes.and_then(|index| found.get(index)) {
            Some(agent) => {
                app.show_in_herdr(&agent.session, &agent.who);
                Next::Close
            }
            None => Next::Stay,
        }
    }

    /// The keys that would be letters in the search.
    fn filter_keys(&mut self, ui: &Ui, list: Id) {
        let filter = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(list, filter));
        for (state, key, _) in FILTERS {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                self.filter = state;
            }
        }
        if takes_slash(ui) {
            let search = Id::unique(("field", "herdr goto"));
            ui.memory_mut(|memory| memory.request_focus(search));
        }
    }

    fn found<'a>(&self, all: &'a [Agent], spaces: &[SpaceInfo]) -> Vec<&'a Agent> {
        let query = self.query.trim().to_lowercase();
        let names: HashMap<_, _> = spaces
            .iter()
            .map(|space| (space.id.as_str(), space.name.to_lowercase()))
            .collect();
        let is_found = |agent: &&Agent| {
            self.filter.is_none_or(|state| state == agent.state)
                && (query.is_empty()
                    || agent.title.to_lowercase().contains(&query)
                    || agent.who.to_string().contains(&query)
                    || names
                        .get(agent.session.as_str())
                        .is_some_and(|name| name.contains(&query)))
        };
        all.iter().filter(is_found).collect()
    }

    /// The one that was chosen, else the one in the focused pane.
    fn place(&self, app: &mut App, found: &[&Agent]) -> usize {
        let chosen = self.chosen.as_ref().and_then(|(session, who)| {
            let mut found = found.iter();
            found.position(|agent| agent.session == *session && agent.who == *who)
        });
        let here = app.space_id();
        let focused = app.pane_now().and_then(|pane| pane.shows);
        let is_focused =
            |agent: &&Agent| agent.session == here && Some(&agent.shown) == focused.as_ref();
        chosen
            .or_else(|| found.iter().position(is_focused))
            .unwrap_or(0)
    }

    fn moved(&self, ui: &Ui, is_search: bool, found: &[&Agent], now: usize) -> usize {
        let pressed =
            |modifiers: Modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
        let plain = |key| pressed(Modifiers::NONE, key);
        let last = found.len().saturating_sub(1);
        if plain(Key::ArrowDown) || pressed(Modifiers::CTRL, Key::N) {
            return (now + 1).min(last);
        }
        if plain(Key::ArrowUp) || pressed(Modifiers::CTRL, Key::P) {
            return now.saturating_sub(1);
        }
        if is_search {
            return now;
        }
        if plain(Key::J) {
            return (now + 1).min(last);
        }
        if plain(Key::K) {
            return now.saturating_sub(1);
        }
        let groups = groups(found);
        let group = groups.iter().position(|group| group.contains(&now));
        let next = match group {
            Some(group) if plain(Key::ArrowRight) => group.checked_add(1),
            Some(group) if plain(Key::ArrowLeft) => group.checked_sub(1),
            _ => return now,
        };
        let next = next.and_then(|next| groups.get(next));
        next.map_or(now, |group| group.start)
    }

    fn search(&mut self, ui: &mut Ui, count: usize) {
        let p = Palette::of(ui);
        let count = plural(count as u64, "agent", "agents");
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                kit::faint(ui, count);
                let field = Field::new("herdr goto", "/ search agents");
                if field.show(ui, &mut self.query).changed() {
                    self.chosen = None;
                }
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (state, _, name) in FILTERS {
                let is_on = self.filter == state;
                let color = if is_on { p.accent } else { p.faint };
                let key = word(ui, name, name, color);
                if is_on {
                    ui.painter().rect_filled(key.rect, 0.0, p.accent);
                    let text = key.rect.shrink2(vec2(look::ch(ui) - 1.0, 0.0));
                    write(ui, text, &[bit(name, p.on_accent)]);
                }
                if key.clicked() {
                    self.filter = state;
                }
            }
        });
    }
}

/// Which of those found are in the same workspace.
fn groups(found: &[&Agent]) -> Vec<Range<usize>> {
    let mut groups: Vec<Range<usize>> = Vec::new();
    for (index, agent) in found.iter().enumerate() {
        match groups.last_mut() {
            Some(group) if found[group.start].session == agent.session => group.end = index + 1,
            _ => groups.push(index..index + 1),
        }
    }
    groups
}

struct Shown<'a> {
    app: &'a App,
    all: &'a [Agent],
    spaces: &'a [SpaceInfo],
    found: &'a [&'a Agent],
    chosen: usize,
}

impl Shown<'_> {
    /// Draws the list. Returns the agent that was pressed.
    fn list(&self, ui: &mut Ui, id: Id, is_moved: bool) -> Option<usize> {
        let mut lines = Vec::new();
        for group in groups(self.found) {
            let session = &self.found[group.start].session;
            let space = self.spaces.iter().position(|space| space.id == *session);
            lines.extend(space.map(Line::Space));
            let last = group.end - 1;
            lines.extend(group.map(|index| Line::Agent(index, index == last)));
        }
        let height = theme::pressable(ui, LINE);
        let tall = ui.ctx().content_rect().height() * 0.46;
        let (_, area) = ui.allocate_space(vec2(ui.available_width(), tall));
        let response = ui.interact(area, id, Sense::focusable_noninteractive());
        response.widget_info(|| WidgetInfo::labeled(Role::ListBox, true, "Agents"));
        let mut pressed = None;
        let mut inner = ui.new_child(UiBuilder::new().id_salt("list").max_rect(area));
        rows(
            &mut inner,
            area,
            "herdr goto",
            (0.0, height, lines.len()),
            |ui, index, area| match index.map(|index| &lines[index]) {
                Some(Line::Space(index)) => self.space(ui, area, &self.spaces[*index]),
                Some(Line::Agent(index, is_last)) => {
                    pressed = pressed.or(self.agent(ui, area, *index, *is_last));
                }
                None => {}
            },
        );
        let is_chosen =
            |line: &Line| matches!(line, Line::Agent(index, _) if *index == self.chosen);
        if is_moved && let Some(line) = lines.iter().position(is_chosen) {
            super::parts::scroll_rows(&inner, "herdr goto", area, line as f32 * height, height);
        }
        pressed
    }

    fn space(&self, ui: &Ui, area: Rect, space: &SpaceInfo) {
        let p = Palette::of(ui);
        let state = of_space(self.all, space);
        let sign = state.sign(self.app.herdr.spaces.marks);
        let mut line = vec![
            bit(format!("{sign} "), state.color(ui)),
            bit(&space.name, p.text).bold(),
        ];
        if space.id == self.app.space_id() {
            line.push(bit(" ◆", p.accent));
        }
        write(ui, area.shrink2(vec2(look::ch(ui), 0.0)), &line);
    }

    fn agent(&self, ui: &mut Ui, area: Rect, index: usize, is_last: bool) -> Option<usize> {
        let p = Palette::of(ui);
        let ch = look::ch(ui);
        let agent = self.found[index];
        let word = agent.state.word();
        let name = format!("{}, {}, {word}", agent.title, agent.who);
        let id = Id::unique(("herdr goto", &agent.session, &agent.who));
        let response = row(ui, area, id, index == self.chosen, &name);
        let line = area.shrink2(vec2(ch, 0.0));
        let branch = if is_last { "└─" } else { "├─" };
        let color = agent.state.color(ui);
        let sign = agent.state.sign(self.app.herdr.spaces.marks);
        write(
            ui,
            line,
            &[bit(format!("{branch} "), p.faint), bit(sign, color)],
        );
        write_right(ui, line, &[bit(word, color)]);
        // As wide as the longest word, so that the addresses are in a column.
        let rest = line.with_max_x(line.right() - 8.0 * ch);
        let who = rest.with_min_x(rest.right() - rest.width() * 0.4);
        let wide = write_right(ui, who, &[bit(agent.who.to_string(), p.faint)]);
        let text = rest
            .with_min_x(rest.left() + 5.0 * ch)
            .with_max_x(rest.right() - wide - ch);
        write(ui, text, &[bit(&agent.title, p.text)]);
        response.clicked().then_some(index)
    }
}
