//! What is around the panes: the tabs, the bars below them, and the bar of a
//! mode.

use eframe::egui::{Id, Rect, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, vec2};

use super::{
    actions::Act,
    bars, drawer,
    look::{self, LINE},
    menus, panes,
    parts::{bit, right_clicked, say, word_at, word_width, write},
    sidebar,
    states::{State, of_space, within},
};
use crate::{app::App, kit::Button, model::Connection, prefs::Layout, theme::Palette, top, views};

const TAB_BAR: f32 = 24.0;
const PHONE_BAR: f32 = 50.0;
/// How far an arrow moves the tabs.
const TAB_STEP: f32 = 160.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let p = Palette::of(ui);
    let all = ui.available_rect_before_wrap();
    ui.painter().rect_filled(all, 0.0, p.page);
    let is_small = app.herdr.is_small;
    let status = app.model.status.clone();
    let is_in_room = status.as_ref().is_some_and(|s| s.room.is_some());
    let is_connecting = status.is_none() && !matches!(app.model.connection, Connection::Offline(_));
    if is_small && app.herdr.is_drawer && is_in_room {
        return drawer::show(app, ui, all);
    }
    let mut main = all;
    if !is_small && (is_in_room || is_connecting) {
        let letters = match app.herdr.spaces.has_sidebar {
            true => app.herdr.spaces.width,
            false => 6.0,
        };
        let width = (letters * look::ch(ui)).round();
        let (side, rest) = all.split_left_right_at_x(all.left() + width);
        sidebar::beside(app, ui, side);
        main = rest;
    }
    let mut main = main.shrink2(vec2(4.0, 0.0));
    main.max.y -= 4.0;
    if !is_in_room {
        return without_room(app, ui, main);
    }
    let height = if is_small { PHONE_BAR } else { TAB_BAR };
    let (top, main) = main.split_top_bottom_at_y(main.top() + height);
    match is_small {
        true => phone_bar(app, ui, top),
        false => tab_bar(app, ui, top),
    }
    let mut bars = ui.new_child(UiBuilder::new().id_salt("herdr bars").max_rect(main));
    bars.spacing_mut().item_spacing.y = 4.0;
    top::show(app, &mut bars);
    bars::strays(app, &mut bars);
    let used = bars.min_rect().height();
    let main = main.with_min_y(main.top() + if used > 0.0 { used + 4.0 } else { 0.0 });
    let main = main.with_max_y(main.bottom() - bars::mode_bar(app, ui, main));
    panes::show(app, ui, main);
    bars::toast(app, ui, all);
    menus::show(app, ui);
}

/// Before the daemon has answered, or without a room, there is nothing to
/// arrange.
fn without_room(app: &mut App, ui: &mut Ui, place: Rect) {
    let mut ui = ui.new_child(UiBuilder::new().id_salt("herdr empty").max_rect(place));
    ui.add_space(4.0);
    top::show(app, &mut ui);
    views::show(app, &mut ui);
    ui.add_space(8.0);
    if ui.add(Button::new("Back to murmur")).clicked() {
        app.set_layout(Layout::Murmur);
    }
}

/// The way out is always there, so that nobody has to know a key for it.
const EXIT: &str = "× exit";
const EXIT_NAME: &str = "Back to murmur";

fn tab_bar(app: &mut App, ui: &mut Ui, place: Rect) {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let place = place.with_max_y(place.top() + LINE);
    let (mut place, exit) = place.split_left_right_at_x(place.right() - word_width(ui, EXIT));
    if word_at(ui, exit, EXIT, EXIT_NAME, p.soft)
        .on_hover_text("Ctrl+B, then Q")
        .clicked()
    {
        app.herdr_act(Act::Detach);
        return;
    }
    let waiting = app.inbox.open().len();
    let key = 3.0 * ch;
    if !app.herdr.spaces.has_sidebar && waiting > 0 {
        let (sign, rest) = place.split_left_right_at_x(place.left() + key);
        let name = format!("{waiting} waiting for you");
        if word_at(ui, sign, "●", &name, p.bad).clicked() {
            app.herdr_act(Act::Waiting);
        }
        place = rest;
    }
    let space = app.space().clone();
    let labels: Vec<_> = space
        .tabs
        .iter()
        .enumerate()
        .map(|(index, tab)| tab.label(index) + if tab.zoom { " Z" } else { "" })
        .collect();
    let width = |label: &String| (label.chars().count() as f32 + 2.0).clamp(8.0, 30.0) * ch;
    let total = labels.iter().map(|label| width(label) + ch).sum::<f32>() + key;
    let is_over = total > place.width();
    if is_over {
        let (before, rest) = place.split_left_right_at_x(place.left() + key);
        let (rest, after) = rest.split_left_right_at_x(rest.right() - key);
        for (place, sign, name, by) in [
            (before, "<", "Earlier tabs", -TAB_STEP),
            (after, ">", "Later tabs", TAB_STEP),
        ] {
            if word_at(ui, place, sign, name, p.faint).clicked() {
                app.herdr.tabs_at += by;
            }
        }
        place = rest;
    }
    let is_over_tabs = ui.rect_contains_pointer(place);
    if is_over_tabs && ui.input(|input| input.smooth_scroll_delta() != vec2(0.0, 0.0)) {
        let by = ui.input(|input| input.smooth_scroll_delta());
        app.herdr.tabs_at -= by.x + by.y;
    }
    if std::mem::take(&mut app.herdr.shows_tab) {
        let before = labels[..space.tab]
            .iter()
            .map(|l| width(l) + ch)
            .sum::<f32>();
        let after = before + width(&labels[space.tab]);
        app.herdr.tabs_at = app.herdr.tabs_at.clamp(
            (after - place.width()).max(0.0),
            before.max(0.0).max(after - place.width()),
        );
    }
    let most = (total - place.width()).max(0.0);
    app.herdr.tabs_at = app.herdr.tabs_at.clamp(0.0, most);
    let mut tabs = ui.new_child(UiBuilder::new().id_salt("herdr tabs").max_rect(place));
    tabs.set_clip_rect(place.intersect(ui.clip_rect()));
    let mut left = place.left() - app.herdr.tabs_at;
    for (index, label) in labels.iter().enumerate() {
        let size = vec2(width(label), LINE);
        let area = Rect::from_min_size(eframe::egui::pos2(left, place.top()), size);
        left += size.x + ch;
        // Of many, only those that can be seen are drawn.
        if area.right() < place.left() || area.left() > place.right() {
            continue;
        }
        tab(app, &mut tabs, area, index, label, &space);
    }
    let add = Rect::from_min_size(eframe::egui::pos2(left - ch, place.top()), vec2(key, LINE));
    if word_at(
        &mut tabs,
        add.translate(vec2(ch, 0.0)),
        "+",
        "New tab",
        p.faint,
    )
    .clicked()
    {
        app.herdr_act(Act::NewTab);
    }
}

fn tab(
    app: &mut App,
    ui: &mut Ui,
    area: Rect,
    index: usize,
    label: &str,
    space: &super::spaces::Space,
) {
    let p = Palette::of(ui);
    let tab = &space.tabs[index];
    let is_now = index == space.tab;
    let response = ui.interact(area, Id::unique(("herdr tab", index)), Sense::click());
    let name = format!("Tab {}", tab.label(index));
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_now, &name));
    let (fill, color) = match is_now {
        true => (p.accent, p.on_accent),
        false if response.hovered() => (p.selected, p.text),
        false => (p.raised, p.soft),
    };
    ui.painter().rect_filled(area, 0.0, fill);
    let word = bit(label, color);
    let word = if tab.name.is_empty() {
        word
    } else {
        word.bold()
    };
    let ch = look::ch(ui);
    let wide = label.chars().count() as f32 * ch;
    let inner = area.shrink2(vec2(ch, 0.0));
    let start = ((inner.width() - wide) / 2.0).max(0.0);
    write(ui, inner.with_min_x(inner.left() + start), &[word]);
    if response.has_focus() {
        let stroke = Stroke::new(2.0, p.accent);
        ui.painter()
            .rect_stroke(area, 0.0, stroke, StrokeKind::Outside);
    }
    if right_clicked(ui, area) {
        let at = response
            .interact_pointer_pos()
            .unwrap_or(area.left_bottom());
        app.open_menu(menus::of_tab(&tab.label(index), index), at);
    }
    if response.clicked() {
        app.go_tab(index);
    }
    let panes: Vec<_> = tab.root.panes().into_iter().cloned().collect();
    response.on_hover_ui(|ui| {
        ui.label(pane_names(app, &panes));
    });
}

pub fn pane_names(app: &App, panes: &[super::tree::Pane]) -> String {
    let names: Vec<_> = panes.iter().map(|pane| app.pane_title(pane)).collect();
    names.join(" · ")
}

fn phone_bar(app: &mut App, ui: &mut Ui, place: Rect) {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let agents = app.herdr.agents.clone();
    let here = app.space_id();
    let spaces = app.all_spaces();
    let Some(space) = spaces.iter().find(|space| space.id == here) else {
        return;
    };
    let line = Rect::from_min_max(place.left_bottom() - vec2(0.0, 2.0), place.right_bottom());
    ui.painter()
        .rect_filled(line.with_max_y(line.top() + 1.0), 0.0, p.line);
    let waiting = app.inbox.open().len();
    let panes = app.tab().root.panes().len();
    let mut right = place.right();
    let mut key = |ui: &mut Ui, sign: &str, name: &str, color| {
        let width = word_width(ui, sign);
        let area = Rect::from_min_max(
            eframe::egui::pos2(right - width, place.top() + 2.0),
            eframe::egui::pos2(right, place.top() + 46.0),
        );
        right -= width;
        word_at(ui, area, sign, name, color).clicked()
    };
    if key(ui, EXIT, EXIT_NAME, p.soft) {
        app.herdr_act(Act::Detach);
        return;
    }
    let (sign, color) = match waiting {
        0 => ("switch", p.faint),
        _ => ("● switch", p.bad),
    };
    let name = format!("Switch workspace, tab or agent. {waiting} waiting for you");
    if key(ui, sign, &name, color) {
        app.herdr_act(Act::Sidebar);
    }
    if panes > 1 {
        if key(ui, "›", "Next pane", p.faint) {
            app.herdr_act(Act::Cycle(true));
        }
        if key(ui, "‹", "Pane before", p.faint) {
            app.herdr_act(Act::Cycle(false));
        }
    }
    let index = app.space().tab;
    let tab = app.tab();
    let ids = tab
        .root
        .panes()
        .iter()
        .position(|pane| pane.id == tab.focus);
    let pane = ids.unwrap_or(0) + 1;
    let tab = format!("  tab {} · {pane}/{panes}", tab.label(index));
    let marks = app.herdr.spaces.marks;
    let state = of_space(&agents, space);
    let count = |state| within(&agents, &here).filter(|a| a.state == state).count();
    let counts = [State::Blocked, State::Done, State::Working];
    let counts = counts.into_iter().filter(|state| count(*state) > 0);
    let counts: Vec<_> = counts
        .map(|state| format!("{} {}", count(state), state.word()))
        .collect();
    let about = match within(&agents, &here).next() {
        _ if !counts.is_empty() => counts.join(" · "),
        Some(_) => "all idle".into(),
        None => "no agents".into(),
    };
    let texts = place.with_max_x(right - ch);
    let first = Rect::from_min_size(texts.min + vec2(0.0, 2.0), vec2(texts.width(), 22.0));
    say(
        ui,
        first,
        &[
            bit(state.sign(marks), state.color(ui)),
            bit(format!(" {}", space.name), p.text).bold(),
            bit(tab, p.faint),
        ],
    );
    let color = if count(State::Blocked) > 0 {
        p.bad
    } else {
        p.faint
    };
    say(ui, first.translate(vec2(0.0, 22.0)), &[bit(about, color)]);
}
