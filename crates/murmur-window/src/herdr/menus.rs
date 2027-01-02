//! The menus of a right-click. The buttons with three dots and "menu" open the same ones.

use eframe::egui::{
    self, Area, Frame, Id, Margin, Order, Pos2, Rect, Response, Role, Sense, Stroke, Ui,
    WidgetInfo, vec2,
};

use super::{
    actions::Act,
    look,
    moves::stepped,
    parts::{bit, word_at, write},
    states::SpaceInfo,
    tree::{Cut, Pane},
};
use crate::{
    app::App,
    theme::{self, Palette},
};

/// The open one: where it is, and an action for each of its words.
pub struct Menu {
    at: Pos2,
    name: String,
    items: Vec<(String, Act)>,
    /// The one that Enter chooses.
    selected: usize,
    /// Where it was drawn, once that is known.
    area: Option<Rect>,
}

/// What a menu is about, before it is open.
pub struct About {
    pub name: String,
    pub items: Vec<(String, Act)>,
}

fn items<const N: usize>(all: [Option<(&str, Act)>; N]) -> Vec<(String, Act)> {
    let all = all.into_iter().flatten();
    all.map(|(name, act)| (name.to_owned(), act)).collect()
}

pub fn of_space(space: &SpaceInfo) -> About {
    let id = || Some(space.id.clone());
    About {
        name: space.name.clone(),
        items: items([
            Some(("Rename", Act::RenameSpace(id()))),
            Some(("Close", Act::CloseSpace(id()))),
        ]),
    }
}

pub fn of_tab(label: &str, index: usize) -> About {
    About {
        name: format!("Tab {label}"),
        items: items([
            Some(("New tab", Act::NewTab)),
            Some(("Rename", Act::RenameTab(Some(index)))),
            Some(("Close", Act::CloseTab(Some(index)))),
        ]),
    }
}

pub fn of_pane(app: &mut App, pane: &Pane) -> About {
    let name = app.pane_title(pane);
    let is_small = app.herdr.is_small;
    let tab = app.tab();
    let (focus, is_zoomed) = (tab.focus, tab.zoom);
    let is_last = tab.root.panes().len() < 2;
    let (id, shows) = (pane.id, pane.shows.is_some());
    let who = app.who_in(pane);
    let is_known = who.is_some_and(|who| app.model.agent(&who).is_some());
    let zoom = if is_zoomed { "Unzoom" } else { "Zoom" };
    About {
        name,
        items: items([
            Some(("Rename pane", Act::RenamePane(Some(id)))),
            (!pane.name.is_empty()).then_some(("Clear pane name", Act::ClearName(id))),
            (!pane.is_empty()).then_some(("Show something else", Act::Another(id))),
            (id != focus).then_some(("Swap with focused pane", Act::SwapWith(id))),
            Some(("Split right", Act::Split(Cut::Right, Some(id)))),
            Some(("Split down", Act::Split(Cut::Down, Some(id)))),
            (!is_last).then_some((zoom, Act::Zoom(Some(id)))),
            (!is_last && !is_small).then_some(("Resize", Act::Resize(id))),
            shows.then_some(("Open its page", Act::Page(Some(id)))),
            is_known.then_some(("More for this agent", Act::More(id))),
            Some(("Close pane", Act::ClosePane(Some(id)))),
        ]),
    }
}

pub fn of_murmur(app: &App) -> About {
    let waiting = app.inbox.open().len();
    let has_pin = app.model.status.as_ref().is_some_and(|s| s.pin_set);
    let lock = if app.model.is_locked() {
        "unlock"
    } else {
        "lock"
    };
    About {
        name: "murmur".into(),
        items: items([
            Some(("goto", Act::Goto)),
            Some(("find anything, or do it", Act::Find)),
            Some(("views", Act::Views)),
            Some(("settings", Act::Settings)),
            Some(("keybinds", Act::Keys)),
            (waiting > 0).then_some((format!("{waiting} waiting for you").as_str(), Act::Waiting)),
            (!app.herdr.is_small).then_some(("hide sidebar", Act::Sidebar)),
            has_pin.then_some((lock, Act::Lock)),
            Some(("reload", Act::Reload)),
            Some(("exit: back to murmur", Act::Detach)),
        ]),
    }
}

/// The button of a menu, for whom a right-click is not possible or not known.
pub fn button(ui: &mut Ui, place: Rect, sign: &str, name: &str) -> Response {
    let color = Palette::of(ui).faint;
    word_at(ui, place, sign, &format!("Menu of {name}"), color)
}

impl App {
    pub(crate) fn open_menu(&mut self, about: About, at: Pos2) {
        self.herdr.menu = Some(Menu {
            at,
            name: about.name,
            items: about.items,
            selected: 0,
            area: None,
        });
    }

    pub(crate) fn menu_key(&mut self, name: &str) {
        let Some(menu) = &mut self.herdr.menu else {
            return;
        };
        match name {
            "escape" | "tab" => self.herdr.menu = None,
            "down" | "j" | "up" | "k" => {
                let is_next = matches!(name, "down" | "j");
                menu.selected = stepped(menu.selected, menu.items.len(), is_next);
            }
            "enter" | "space" => {
                let chosen = menu.items.get(menu.selected).map(|(_, act)| act.clone());
                self.herdr.menu = None;
                if let Some(act) = chosen {
                    self.herdr_act(act);
                }
            }
            _ => {}
        }
    }
}

/// Draws the open menu above everything, inside of the window.
pub fn show(app: &mut App, ui: &Ui) {
    let Some(mut menu) = app.herdr.menu.take() else {
        return;
    };
    let ctx = ui.ctx().clone();
    let (pressed, at) = ctx.input(|input| {
        let pointer = &input.pointer;
        (pointer.any_pressed(), pointer.interact_pos())
    });
    let is_outside = |area: Rect| at.is_some_and(|at| !area.contains(at));
    if pressed && menu.area.is_some_and(is_outside) {
        ctx.request_repaint();
        return;
    }
    let (ch, height) = (look::ch(ui), theme::pressable(ui, 24.0));
    let longest = menu.items.iter().map(|(name, _)| name.chars().count());
    let width = (longest.max().unwrap_or(0) as f32 + 4.0).max(20.0) * ch;
    let size = vec2(width, height * menu.items.len() as f32) + vec2(2.0, 10.0);
    let space = ctx.content_rect().shrink(4.0);
    let most = (space.max - size).max(space.min);
    let corner = menu.at.clamp(space.min, most);
    let mut chosen = None;
    let shown = Area::new(Id::unique("herdr menu"))
        .order(Order::Foreground)
        .fixed_pos(corner)
        .constrain(false)
        .show(&ctx, |ui| {
            let p = Palette::of(ui);
            Frame::new()
                .fill(p.page)
                .stroke(Stroke::new(1.0, p.accent))
                .inner_margin(Margin::symmetric(0, 4))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (index, (name, act)) in menu.items.iter().enumerate() {
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(width, height), Sense::click());
                        response.widget_info(|| WidgetInfo::labeled(Role::MenuItem, true, name));
                        if response.hovered() && ctx.input(|i| i.pointer.is_moving()) {
                            menu.selected = index;
                        }
                        let is_chosen = menu.selected == index;
                        if is_chosen {
                            ui.painter().rect_filled(rect, 0.0, p.accent);
                        }
                        let color = if is_chosen { p.on_accent } else { p.text };
                        write(ui, rect.shrink2(vec2(2.0 * ch, 0.0)), &[bit(name, color)]);
                        if response.clicked() {
                            chosen = Some(act.clone());
                        }
                    }
                });
        });
    let name = menu.name.clone();
    shown
        .response
        .widget_info(|| WidgetInfo::labeled(egui::Role::Menu, true, &name));
    menu.area = Some(shown.response.rect);
    match chosen {
        Some(act) => {
            app.herdr_act(act);
            ctx.request_repaint();
        }
        None => app.herdr.menu = Some(menu),
    }
}
