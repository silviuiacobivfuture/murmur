//! The live map in Rooms: the machines of the shown room, their agents and who talks to
//! whom, and below it the other rooms. Nothing moves until something happens.

mod facts;
mod layout;
mod paint;
mod rooms;
mod waiting;
mod ways;

use std::collections::HashSet;

use eframe::egui::{
    Align, Id, Key, Layout, Modifiers, Pos2, Rect, Role, Sense, Ui, Vec2, WidgetInfo, vec2,
};
use murmur_core::{Address, MachineId, Recipient};
use murmur_proto::MachineInfo;

use self::facts::{Fact, Is};
use super::{
    guide,
    joining::{self, Missing},
    overview,
};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    motion, people,
    text::plural,
    theme::{self, Palette},
};

pub use self::facts::{WaitingAgents, told};

/// From this number of agents on, those that do nothing are together behind one line.
const MANY: usize = 30;
const MANY_SMALL: usize = 12;
/// The map begins a little left of the text around it, where its lines are.
const HANGS: f32 = 8.0;

/// What the map remembers.
#[derive(Default)]
pub struct Map {
    /// Machines whose quiet agents are shown one by one.
    opened: HashSet<MachineId>,
    /// The one cell that Tab stops at.
    marked: Option<Id>,
    ways: ways::Ways,
}

/// A machine with what is shown of it.
struct Group<'a> {
    machine: &'a MachineInfo,
    agents: Vec<Fact>,
    /// How many of them are behind one line.
    folded: Vec<(Is, usize)>,
    has_fold: bool,
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let waiting = WaitingAgents::of(app);
    here(app, ui, &waiting);
    waiting::show(app, ui);
    rooms::others(app, ui, &waiting);
}

fn here(app: &mut App, ui: &mut Ui, waiting: &WaitingAgents) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let Some(name) = &status.room else { return };
    let talks = facts::talks(app);
    let small = theme::is_narrow(ui.ctx());
    let mut groups: Vec<_> = status
        .machines
        .iter()
        .map(|machine| {
            let agents = machine.agents.iter();
            let agents = agents.map(|agent| facts::fact(app, machine, agent, waiting, &talks));
            let mut agents: Vec<_> = agents.collect();
            agents.sort_by_key(|one| !one.is_lead);
            Group {
                machine,
                agents,
                folded: Vec::new(),
                has_fold: false,
            }
        })
        .collect();
    let count = groups.iter().map(|group| group.agents.len()).sum::<usize>();
    if count == 0 && guide::is_on_home(app) {
        return;
    }
    let everybody = groups.iter().flat_map(|group| &group.agents);
    let counts = facts::counts(everybody.map(|one| one.is));
    if count > if small { MANY_SMALL } else { MANY } {
        for group in &mut groups {
            fold(app, group);
        }
    }
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let open = Button::new("Open the room").blocked(app.model.blocked());
            if ui.add(open).clicked() {
                app.open_room(ui.ctx(), &app.here());
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let mark = people::shown(&status).and_then(people::mark);
                match small {
                    // The room is the title of the view there.
                    true => kit::heading(ui, "Agents"),
                    false => kit::heading(ui, &format!("Agents in {name}")),
                };
                if let Some(mark) = mark.filter(|_| !small) {
                    let guest = Palette::of(ui).guest;
                    kit::text_in(ui, mark, theme::medium(theme::SMALL), guest);
                }
            });
        });
    });
    legend(ui, &counts);
    draw(app, ui, &groups, &talks);
    if count == 0 {
        joining::explain(app, ui, &Missing::Agents);
    } else {
        // Each machine without one has its own button.
        let empty = status.machines.iter().filter(|one| one.agents.is_empty());
        for machine in empty.filter(|one| !one.is_foreign) {
            ui.add_space(8.0);
            let title = format!("No agent on {}", machine.name);
            kit::text(ui, title, theme::medium(theme::BODY), None);
            joining::begin(app, ui, Some(machine));
        }
    }
    ui.add_space(12.0);
}

/// How many there are of each, which also says what the marks mean.
fn legend(ui: &mut Ui, counts: &[(Is, usize)]) {
    if counts.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(16.0, 4.0);
        for ((is, _), words) in counts.iter().zip(told(counts)) {
            kit::badge(ui, is.icon(), &words, is.tone());
        }
    });
}

/// Puts the agents of a machine that do nothing behind one line.
fn fold(app: &App, group: &mut Group<'_>) {
    let is_open = app.home.map.opened.contains(&group.machine.id);
    let quiet = group.agents.iter().filter(|one| one.is_quiet);
    let quiet: Vec<_> = quiet.map(|one| one.is).collect();
    if quiet.len() < 2 {
        return;
    }
    group.has_fold = true;
    if !is_open {
        group.folded = facts::counts(quiet.into_iter());
        group.agents.retain(|one| !one.is_quiet);
    }
}

fn cell_id(to: &Address) -> Id {
    Id::unique(("map", to))
}

fn draw(app: &mut App, ui: &mut Ui, groups: &[Group<'_>], talks: &[facts::Talk]) {
    let counts: Vec<_> = groups
        .iter()
        .map(|group| group.agents.len() + usize::from(group.has_fold))
        .collect();
    let width = ui.available_width() + HANGS;
    let mut placed = layout::place(&counts, width);
    let (_, area) = ui.allocate_space(vec2(ui.available_width(), placed.height));
    let by = (area.min - vec2(HANGS, 0.0)).to_vec2();
    let all = placed.heads.iter_mut();
    for rect in all.chain(placed.cells.iter_mut().flatten()) {
        *rect = rect.translate(by);
    }
    let place_of = |who: &Address| {
        let mut all = groups.iter().zip(&placed.cells);
        all.find_map(|(group, cells)| {
            let index = group.agents.iter().position(|one| one.to == *who)?;
            cells.get(index).copied()
        })
    };
    let here = app.here();
    let is_loaded = app.model.history.loaded;
    app.home
        .map
        .ways
        .show(ui, (&here, is_loaded, motion::is_still()), talks, place_of);
    // Every cell in the order of the map, for the arrow keys.
    let ids: Vec<_> = groups
        .iter()
        .flat_map(|group| {
            let fold = Id::unique(("map fold", group.machine.id.0));
            let agents = group.agents.iter().map(|one| cell_id(&one.to));
            agents.chain(group.has_fold.then_some(fold))
        })
        .collect();
    let marked = app.home.map.marked.filter(|id| ids.contains(id));
    app.home.map.marked = marked.or(ids.first().copied());
    for ((group, cells), head) in groups.iter().zip(&placed.cells).zip(&placed.heads) {
        machine(app, ui, group, *head);
        for (one, rect) in group.agents.iter().zip(cells) {
            agent(app, ui, one, *rect);
        }
        if let Some(rect) = cells.last().filter(|_| group.has_fold) {
            folded(app, ui, group, *rect);
        }
    }
    step(app, ui, &ids, &placed.cells.concat());
}

/// The arrow keys go from one agent to another.
fn step(app: &mut App, ui: &Ui, ids: &[Id], cells: &[Rect]) {
    let focused = ui.memory(|memory| memory.focused());
    let Some(now) = ids.iter().position(|id| Some(*id) == focused) else {
        return;
    };
    app.home.map.marked = focused;
    let ways = [
        (Key::ArrowRight, Vec2::RIGHT),
        (Key::ArrowLeft, Vec2::LEFT),
        (Key::ArrowDown, Vec2::DOWN),
        (Key::ArrowUp, Vec2::UP),
    ];
    for (key, to) in ways {
        let Some(next) = layout::next(cells, cells[now], to) else {
            continue;
        };
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
            kit::marks::mark(ui.ctx(), ids[next]);
            app.home.map.marked = Some(ids[next]);
            ui.scroll_to_rect(cells[next].expand(8.0), None);
        }
    }
    // Where there is none, the keys go on with what is above or below the map.
    let has_next = [Vec2::UP, Vec2::DOWN]
        .iter()
        .all(|to| layout::next(cells, cells[now], *to).is_some());
    if has_next {
        kit::marks::note_choice(ui.ctx(), ids[now]);
    }
}

/// A place to press. Only the marked one is a stop of the Tab key.
fn press(app: &App, ui: &mut Ui, id: Id, rect: Rect, name: &str) -> eframe::egui::Response {
    let has_stop = app.home.map.marked == Some(id) || ui.memory(|memory| memory.has_focus(id));
    let sense = if has_stop {
        Sense::click()
    } else {
        Sense::CLICK
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    kit::marks::note(ui, id, rect, false);
    paint::warm(ui, &response, rect);
    kit::focus_ring(ui, &response, theme::RADIUS);
    response
}

fn machine(app: &mut App, ui: &mut Ui, group: &Group<'_>, rect: Rect) {
    let one = group.machine;
    let mut about = Vec::new();
    if !one.online {
        about.push("Offline");
    }
    if group.agents.is_empty() && !group.has_fold {
        about.push("No agent");
    }
    let about = about.join(" · ");
    let of = people::other(one).map(|name| format!("of {name}"));
    let name = [
        Some(format!("Machine {}", one.name)),
        of.clone(),
        Some(about.clone()).filter(|about| !about.is_empty()),
    ];
    let name = name.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let id = Id::unique(("map machine", one.id.0));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    paint::warm(ui, &response, rect);
    kit::focus_ring(ui, &response, theme::RADIUS);
    if ui.is_rect_visible(rect) {
        let p = Palette::of(ui);
        let glyph = match one.online {
            true => kit::machine_icon(one.is_this),
            false => icons::WIFI_SLASH,
        };
        let color = if one.online { p.text } else { p.soft };
        let y = rect.center().y + 3.0;
        let font = theme::icon(theme::ICON);
        let mut x = paint::write(
            ui,
            Pos2::new(rect.left(), y),
            paint::cut(ui, glyph, font, p.soft, 24.0),
        );
        let small = theme::regular(theme::SMALL);
        let parts = [
            (one.name.as_str(), theme::medium(theme::BODY), color, 0.7),
            (of.as_deref().unwrap_or(""), small.clone(), p.guest, 1.0),
            (&about, small, p.faint, 1.0),
        ];
        for (text, font, color, share) in parts {
            if !text.is_empty() {
                x += 6.0;
                let left = (rect.right() - x).min(rect.width() * share);
                x = paint::write(ui, Pos2::new(x, y), paint::cut(ui, text, font, color, left));
            }
        }
    }
    if response.clicked() {
        app.open_machine(&one.name);
    }
}

fn agent(app: &mut App, ui: &mut Ui, one: &Fact, rect: Rect) {
    let id = cell_id(&one.to);
    let helpers = one.subagents as u64;
    let helpers = (helpers > 0).then(|| plural(helpers, "subagent", "subagents"));
    let name = [
        Some(one.title.clone()),
        Some(one.to.to_string()),
        one.is_lead.then(|| "lead".into()),
        Some(one.is.word(1).into()),
        Some(one.words.clone()),
        helpers.clone(),
    ];
    let name = name.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let response = press(app, ui, id, rect, &name);
    overview::drop_target(app, ui, rect, &Recipient::Agent(one.to.clone()));
    if ui.is_rect_visible(rect) {
        paint::agent(ui, one, rect);
    }
    let response = match app.is_dragging() {
        true => response,
        false => response.on_hover_ui(|ui| {
            ui.set_max_width(400.0);
            kit::note(ui, one.to.to_string());
            kit::faint(ui, &one.words);
            if let Some(helpers) = helpers {
                kit::faint(ui, helpers);
            }
            kit::faint(ui, "Drag it into another room, or press M");
        }),
    };
    if response.clicked() {
        app.open_agent(one.to.clone());
    }
}

/// Agents that do nothing, if there are many.
fn folded(app: &mut App, ui: &mut Ui, group: &Group<'_>, rect: Rect) {
    let id = group.machine.id;
    let is_open = group.folded.is_empty();
    let words = match is_open {
        true => "Show fewer".to_owned(),
        false => told(&group.folded).join(", "),
    };
    let name = format!("{words} on {}", group.machine.name);
    let response = press(app, ui, Id::unique(("map fold", id.0)), rect, &name);
    if ui.is_rect_visible(rect) {
        let p = Palette::of(ui);
        let middle = paint::mark(ui, rect, Is::Idle, icons::ROBOT);
        let x = middle.x + paint::MARK / 2.0 + 10.0;
        let width = rect.right() - 8.0 - x;
        let title = paint::cut(ui, &words, theme::medium(theme::BODY), p.text, width);
        let y = rect.center().y;
        let above = if is_open { 0.0 } else { 9.0 };
        paint::write(ui, Pos2::new(x, y - above), title);
        if !is_open {
            let small = theme::regular(theme::SMALL);
            let more = paint::cut(ui, "Show them", small, p.soft, width);
            paint::write(ui, Pos2::new(x, y + 10.0), more);
        }
    }
    if response.clicked() && !app.home.map.opened.remove(&id) {
        app.home.map.opened.insert(id);
    }
}
