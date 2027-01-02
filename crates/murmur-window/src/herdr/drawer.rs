//! The workspaces, tabs and agents over all of a window that is as small as a
//! phone.

use eframe::egui::{Id, Rect, Ui, vec2};

use super::{
    actions::Act,
    frame::pane_names,
    look::{self, LINE},
    menus,
    parts::{bit, right_clicked, row, word_at, word_width, write},
    sidebar::{HEADING, agent_row, agents_heading, heading, keys_line, space_row, this_machine},
    states::sorted,
    ways::{view_row, views_heading},
};
use crate::{
    app::{App, View},
    icons,
    theme::{self, Palette},
};

/// Over all of a small window, with the tabs among the lists.
pub fn show(app: &mut App, ui: &mut Ui, all: Rect) {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let key = theme::pressable(ui, LINE);
    let (top, rest) = all.split_top_bottom_at_y(all.top() + key);
    write(
        ui,
        top.shrink2(vec2(ch, 0.0)),
        &[bit("switch", p.text).bold()],
    );
    let close = top.with_min_x(top.right() - word_width(ui, "× close"));
    if word_at(ui, close, "× close", "× close", p.faint).clicked() {
        app.herdr_act(Act::Sidebar);
    }
    ui.painter()
        .rect_filled(rest.with_max_y(rest.top() + 1.0), 0.0, p.line);
    let spaces_info = app.all_spaces();
    let everybody = app.herdr.agents.clone();
    let shown = sorted(&everybody, app.herdr.spaces.sort);
    let tabs = app.space().tabs.len();
    // What is in the list, from the top, each with its height.
    let row_height = theme::pressable(ui, 2.0 * LINE) + 2.0;
    let mut parts = vec![(Part::Spaces, HEADING + 8.0)];
    parts.extend((0..spaces_info.len()).map(|index| (Part::Space(index), row_height)));
    parts.push((Part::Keys, key));
    parts.push((Part::Tabs, HEADING + 8.0));
    parts.extend((0..tabs).map(|index| (Part::Tab(index), row_height)));
    parts.push((Part::NewTab, key));
    parts.push((Part::Agents, HEADING + 8.0));
    parts.extend((0..shown.len()).map(|index| (Part::Agent(index), row_height)));
    parts.push((Part::Views, HEADING + 8.0));
    if app.herdr.spaces.has_views {
        let views = View::TABS.into_iter();
        parts.extend(views.map(|view| (Part::View(view), key)));
    }
    let total: f32 = parts.iter().map(|(_, height)| height).sum();
    let count = spaces_info.len() + shown.len();
    let mut list = ui.new_child(eframe::egui::UiBuilder::new().max_rect(rest));
    list.set_clip_rect(rest.with_min_y(rest.top() + 1.0));
    eframe::egui::ScrollArea::vertical()
        .id_salt("herdr drawer")
        .auto_shrink(false)
        .show_viewport(&mut list, |ui, seen| {
            ui.set_height(total);
            ui.set_width(rest.width());
            let start = ui.max_rect().min;
            let mut y = 0.0;
            for (part, height) in parts {
                let area = Rect::from_min_size(start + vec2(0.0, y), vec2(rest.width(), height));
                y += height;
                if y < seen.top() || y - height > seen.bottom() {
                    continue;
                }
                let below = area.with_min_y(area.top() + 8.0);
                let row = area.with_max_y(area.bottom() - 2.0);
                match part {
                    Part::Spaces => {
                        heading(ui, below, "spaces");
                        this_machine(app, ui, below);
                    }
                    Part::Tabs => heading(ui, below, "tabs"),
                    Part::Agents => agents_heading(app, ui, below),
                    Part::Views => views_heading(app, ui, below),
                    Part::View(view) => view_row(app, ui, area, view),
                    Part::Keys => keys_line(app, ui, area),
                    Part::NewTab => {
                        let place = area.with_max_x(area.left() + word_width(ui, "new tab"));
                        if word_at(ui, place, "new tab", "new tab", p.faint).clicked() {
                            app.herdr_act(Act::NewTab);
                        }
                    }
                    Part::Space(index) => {
                        let space = &spaces_info[index];
                        space_row(app, ui, row, (index, count), space, &everybody, false);
                    }
                    Part::Tab(index) => tab_row(app, ui, row, index),
                    Part::Agent(index) => {
                        let numbers = (spaces_info.len() + index, count);
                        agent_row(app, ui, row, numbers, shown[index], &spaces_info);
                    }
                }
            }
        });
    menus::show(app, ui);
}

/// What the list of a small window is made of.
enum Part {
    Spaces,
    Space(usize),
    Keys,
    Tabs,
    Tab(usize),
    NewTab,
    Views,
    View(View),
    Agents,
    Agent(usize),
}

fn tab_row(app: &mut App, ui: &mut Ui, area: Rect, index: usize) {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let space = app.space();
    let is_now = index == space.tab;
    let Some(tab) = space.tabs.get(index).cloned() else {
        return;
    };
    let label = tab.label(index);
    let name = format!("tab {label}");
    let response = row(
        ui,
        area,
        Id::unique(("herdr tab row", index)),
        is_now,
        &name,
    );
    let more = area.with_min_x(area.right() - 44.0);
    let text = area.with_max_x(more.left()).shrink2(vec2(ch, 0.0));
    let top = text.with_max_y(text.top() + LINE);
    let title = match is_now {
        true => bit(&label, p.text).bold(),
        false => bit(&label, p.soft),
    };
    write(ui, top, &[title]);
    let panes: Vec<_> = tab.root.panes().into_iter().cloned().collect();
    let below = [bit(pane_names(app, &panes), p.faint)];
    write(ui, top.translate(vec2(0.0, LINE)), &below);
    let menu = menus::button(ui, more, icons::DOTS_THREE_VERTICAL, &name).clicked();
    if menu || right_clicked(ui, area) {
        app.open_menu(menus::of_tab(&label, index), more.left_bottom());
    } else if response.clicked() {
        app.go_tab(index);
    }
}
