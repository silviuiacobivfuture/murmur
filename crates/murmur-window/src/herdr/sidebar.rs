//! The workspaces and the agents, at the side of the panes, or over all of a
//! window that is as small as a phone.

use eframe::egui::{Id, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};

use super::{
    actions::Act,
    look::{self, LINE},
    menus,
    parts::{
        arrows, bit, border, place_width, right_clicked, row, rows, say, word_at, word_width,
        write, write_place, write_right,
    },
    spaces::{LEAST_WIDTH, MOST_WIDTH, Sort},
    states::{Agent, SpaceInfo, of_space, sorted},
    tree::in_bounds,
    ways,
};
use crate::{
    app::App,
    icons, moving,
    text::one_line,
    theme::{self, Palette},
    whose::Place,
};

/// A workspace has two lines and some space below them.
const SPACE: f32 = 50.0;
const AGENT: f32 = 40.0;
pub const HEADING: f32 = 26.0;

fn id(index: usize) -> Id {
    Id::unique(("herdr side", index))
}

pub fn heading(ui: &Ui, place: Rect, text: &str) {
    let ch = look::ch(ui);
    let line = place.shrink2(vec2(2.0 * ch, 0.0));
    let color = Palette::of(ui).faint;
    let line = line.with_max_y(line.top() + LINE);
    say(ui, line, &[bit(text, color).bold()]);
}

pub fn beside(app: &mut App, ui: &mut Ui, side: Rect) {
    let p = Palette::of(ui);
    let is_slim = !app.herdr.spaces.has_sidebar;
    let line = side.with_min_x(side.right() - 1.0);
    ui.painter().rect_filled(line, 0.0, p.line);
    let inner = side.with_max_x(side.right() - 1.0);
    if is_slim {
        let (list, more) = inner.split_top_bottom_at_y(inner.bottom() - LINE);
        spaces(app, ui, list, true);
        let key = more.with_max_x(more.left() + word_width(ui, "»"));
        if word_at(ui, key, "»", "Show the sidebar", p.faint).clicked() {
            app.herdr_act(Act::Sidebar);
        }
        return;
    }
    let height = inner.height() - LINE - 1.0;
    let first = (height * app.herdr.spaces.share).round();
    let (list, rest) = inner.split_top_bottom_at_y(inner.top() + first);
    let (keys, agents_at) = rest.split_top_bottom_at_y(rest.top() + LINE);
    spaces(app, ui, list, false);
    keys_line(app, ui, keys);
    let divider = agents_at.with_max_y(agents_at.top() + 1.0);
    ui.painter().rect_filled(divider, 0.0, p.line);
    let below = agents_at.with_min_y(divider.bottom());
    let (agents_at, views_at) = below.split_top_bottom_at_y(ways::top(app, below));
    agents(app, ui, agents_at);
    ways::show(app, ui, views_at);
    let name = "Border between workspaces and agents";
    let place = divider.expand2(vec2(0.0, 4.0));
    if let Some(at) = border(ui, place, Id::unique("herdr divide"), name, false) {
        app.herdr.spaces.share = in_bounds((at.y - side.top()) / side.height());
    }
    let place = line.expand2(vec2(3.0, 0.0));
    let name = "Border of the sidebar";
    if let Some(at) = border(ui, place, Id::unique("herdr edge"), name, true) {
        let letters = ((at.x - side.left()) / look::ch(ui)).round();
        app.herdr.spaces.width = letters.clamp(LEAST_WIDTH, MOST_WIDTH);
        app.shifted();
    }
}

pub fn keys_line(app: &mut App, ui: &mut Ui, place: Rect) {
    let color = Palette::of(ui).faint;
    let new = place.with_max_x(place.left() + word_width(ui, "new"));
    if word_at(ui, new, "new", "New workspace", color).clicked() {
        app.herdr_act(Act::NewSpace);
    }
    let menu = place.with_min_x(place.right() - word_width(ui, "menu"));
    if menus::button(ui, menu, "menu", "murmur").clicked() {
        app.open_menu(menus::of_murmur(app), menu.left_bottom());
    }
}

/// Which machine this window belongs to, at the right end of a heading.
pub fn this_machine(app: &App, ui: &Ui, area: Rect) {
    let status = app.model.status.as_ref();
    let own = status.and_then(|status| status.machines.iter().find(|m| m.is_this));
    let Some(own) = own else {
        return;
    };
    let ch = look::ch(ui);
    let line = area.with_max_y(area.top() + LINE).shrink2(vec2(ch, 0.0));
    let line = line.with_min_x((line.left() + 8.0 * ch).min(line.right()));
    let place = Place {
        agent: None,
        machine: own.name.to_string(),
        is_this: true,
    };
    let color = Palette::of(ui).soft;
    let wide = place_width(ui, &place).min(line.width());
    let line = line.with_min_x(line.right() - wide);
    write_place(ui, line, &place, color);
    let whole = ui.interact(line, Id::unique("herdr this machine"), Sense::hover());
    let name = format!("This is {}", own.name);
    whole.widget_info(|| WidgetInfo::labeled(Role::Label, true, &name));
}

/// The workspaces, each with a menu.
fn spaces(app: &mut App, ui: &mut Ui, place: Rect, is_slim: bool) {
    let all = app.all_spaces();
    let agents = app.herdr.agents.clone();
    let count = all.len() + if is_slim { 0 } else { agents.len() };
    let (head, height) = match is_slim {
        true => (0.0, 30.0),
        false => (HEADING, SPACE),
    };
    rows(
        ui,
        place,
        "herdr spaces",
        (head, height, all.len()),
        |ui, index, area| {
            let Some(index) = index else {
                heading(ui, area, "spaces");
                return this_machine(app, ui, area);
            };
            let lines = if is_slim { LINE } else { 2.0 * LINE };
            let area = area.with_max_y(area.top() + lines);
            space_row(app, ui, area, (index, count), &all[index], &agents, is_slim);
        },
    );
}

pub fn space_row(
    app: &mut App,
    ui: &mut Ui,
    area: Rect,
    (index, count): (usize, usize),
    space: &SpaceInfo,
    agents: &[Agent],
    is_slim: bool,
) {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let state = of_space(agents, space);
    let here = app.space_id();
    let is_now = space.id == *app.herdr.aim.as_ref().unwrap_or(&here);
    let (number, word) = (index + 1, state.word());
    let name = format!(
        "workspace {number}, {}, {}, {word}",
        space.name, space.about
    );
    let response = row(ui, area, id(index), is_now, &name);
    arrows(ui, &response, index, count, id);
    let sign = state.sign(app.herdr.spaces.marks);
    let mark = bit(sign, state.color(ui));
    if is_slim {
        write(ui, area, &[bit(number.to_string(), p.faint), mark]);
    } else {
        let more = Rect::from_min_size(
            pos2(area.right() - 3.0 * ch, area.top()),
            vec2(3.0 * ch, area.height().min(2.0 * LINE)),
        );
        let text = area.with_max_x(more.left()).shrink2(vec2(ch, 0.0));
        let top = text.with_max_y(text.top() + LINE);
        write(ui, top, &[bit(number.to_string(), p.faint)]);
        let top = top.with_min_x(top.left() + 2.0 * ch);
        let title = match is_now {
            true => bit(&space.name, p.text).bold(),
            false => bit(&space.name, p.soft),
        };
        let mut after = vec![mark];
        if space.waiting > 0 {
            after.push(bit(format!(" {}", space.waiting), p.bad));
        }
        let taken = (1.0 + space.waiting.to_string().len() as f32 + 1.0) * ch;
        let wide = write(ui, top.with_max_x(top.right() - taken), &[title]);
        write(ui, top.with_min_x(top.left() + wide + ch), &after);
        let color = match (space.is_guest, is_now) {
            (true, _) => p.guest,
            (false, true) => look::extra(ui).purple,
            (false, false) => p.faint,
        };
        let about = [bit(&space.about, color)];
        write(ui, top.translate(vec2(0.0, LINE)), &about);
        let button = more.with_max_y(more.top() + theme::pressable(ui, LINE).min(area.height()));
        if menus::button(ui, button, icons::DOTS_THREE_VERTICAL, &space.name).clicked() {
            app.open_menu(menus::of_space(space), button.left_bottom());
        }
    }
    if right_clicked(ui, area) {
        let at = ui.input(|input| input.pointer.interact_pos());
        app.open_menu(menus::of_space(space), at.unwrap_or(area.left_bottom()));
    } else if response.clicked() {
        app.go_space(&space.id);
        app.give_keys();
    }
}

/// Everybody, in the order that was chosen.
fn agents(app: &mut App, ui: &mut Ui, place: Rect) {
    let all = app.herdr.agents.clone();
    let spaces = app.all_spaces();
    let shown = sorted(&all, app.herdr.spaces.sort);
    let count = spaces.len() + shown.len();
    rows(
        ui,
        place,
        "herdr agents",
        (HEADING, AGENT, shown.len()),
        |ui, index, area| match index {
            None => agents_heading(app, ui, area),
            Some(index) => {
                let numbers = (spaces.len() + index, count);
                agent_row(app, ui, area, numbers, shown[index], &spaces);
            }
        },
    );
    if shown.is_empty() {
        let color = Palette::of(ui).faint;
        let text = match app.model.status {
            Some(_) => "no agents",
            None => "connecting",
        };
        let line = place.translate(vec2(look::ch(ui), HEADING + 8.0));
        say(ui, line.with_max_y(line.top() + LINE), &[bit(text, color)]);
    }
}

pub fn agents_heading(app: &mut App, ui: &mut Ui, area: Rect) {
    heading(ui, area, "agents");
    let sort = app.herdr.spaces.sort;
    let word = sort.word();
    let key = area.with_min_x(area.right() - word_width(ui, word) - look::ch(ui));
    let key = key
        .with_max_x(key.right() - look::ch(ui))
        .with_max_y(key.top() + LINE);
    let name = format!("Sorted: {word}. Change it");
    if word_at(ui, key, word, &name, Palette::of(ui).faint).clicked() {
        app.herdr.spaces.sort = match sort {
            Sort::Grouped => Sort::Priority,
            Sort::Priority => Sort::Grouped,
        };
    }
}

pub fn agent_row(
    app: &mut App,
    ui: &mut Ui,
    area: Rect,
    (index, count): (usize, usize),
    agent: &Agent,
    spaces: &[SpaceInfo],
) {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let space = spaces.iter().find(|space| space.id == agent.room);
    let mut about = space.map_or_else(String::new, |space| space.name.clone());
    let kept = app.herdr.spaces.all.get(&agent.room);
    let place = kept.and_then(|space| Some((space, space.place_of(&agent.shown)?.0)));
    if let Some((space, index)) = place {
        about = format!("{about} · {}", space.tabs[index].label(index));
    }
    let is_here = agent.room == app.space_id();
    let focused = app.pane_now().and_then(|pane| pane.shows);
    let is_now = is_here && focused.as_ref() == Some(&agent.shown);
    let word = agent.state.word();
    let name = format!("{}, {}, {word}, {about}", agent.title, agent.who);
    let named = app.named_there(agent, false);
    let response = row(ui, area, id(index), is_now, &name);
    arrows(ui, &response, index, count, id);
    // It has its own menu, and can be taken to another room.
    if is_here {
        moving::agent_shown(ui, area, &agent.who);
    }
    let text = area.shrink2(vec2(ch, 0.0));
    let top = text.with_max_y(text.top() + LINE);
    let color = agent.state.color(ui);
    let sign = agent.state.sign(app.herdr.spaces.marks);
    write(ui, top, &[bit(sign, color)]);
    let wide = write_right(ui, top, &[bit(word, color)]);
    let title = Rect::from_min_max(
        pos2(top.left() + 2.0 * ch, top.top()),
        pos2(top.right() - wide - ch, top.bottom()),
    );
    let title_color = if is_now { p.text } else { p.soft };
    write(ui, title, &[bit(&agent.title, title_color).bold()]);
    let below = top
        .with_min_x(top.left() + 2.0 * ch)
        .translate(vec2(0.0, LINE));
    let color = if agent.human.is_some() {
        p.guest
    } else {
        p.faint
    };
    let wide = named
        .place
        .map_or(0.0, |place| write_place(ui, below, &place, p.soft) + ch);
    write(
        ui,
        below.with_min_x(below.left() + wide),
        &[bit(about, color)],
    );
    if response.clicked() {
        app.show_in_herdr(&agent.room, &agent.who);
    }
    response.on_hover_ui(|ui| {
        ui.label(&agent.title);
        ui.label(agent.who.to_string());
        let activity = one_line(&agent.activity, 200);
        if !activity.is_empty() {
            ui.label(activity);
        }
    });
}
