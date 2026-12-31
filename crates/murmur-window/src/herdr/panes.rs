//! The panes of the open tab: in each what its agent does, what it asks, a line
//! to write to it, and who it is.

use std::time::Duration;

use eframe::egui::{
    CornerRadius, Id, Rect, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo,
    pos2, vec2,
};
use murmur_core::{Address, Recipient};
use murmur_proto::{Event, InboxItem};

use super::{
    Where,
    actions::Act,
    chooser,
    feed_keys::scroll_with_keys,
    look::{self, LINE, NARROW},
    menus,
    parts::{bit, border, named_width, pressed_down, right_clicked, say, write_named},
    prompt,
    states::Agent,
    tree::{Cut, Id as PaneId, Pane, divided},
};
use crate::{
    app::App,
    icons,
    inbox::key_of,
    kit::Button,
    look::policy,
    text::one_line,
    theme::{self, Palette},
    views::{cards, dialogs, home, work, work_lines::stamp},
    whose::Named,
};

/// The most of a pane that the cards take, so that some work is always there.
const MOST_ASKED: f32 = 0.78;
/// After the cards moved, they take no press for this long.
const SETTLED: Duration = Duration::from_millis(620);

pub fn feed_id(pane: PaneId) -> Id {
    Id::unique(("herdr feed", pane))
}

pub fn show(app: &mut App, ui: &mut Ui, area: Rect) {
    let panes = app.visible_panes();
    note_places(app, ui, &panes);
    let is_framed = panes.len() > 1;
    let (places, borders) = app.tab().root.places(area);
    let mut seen: Vec<Address> = Vec::new();
    for pane in &panes {
        let place = places.iter().find(|(id, _)| *id == pane.id);
        let place = place
            .filter(|_| is_framed)
            .map_or(area, |(_, place)| *place);
        let who = app.who_in(pane);
        // Twice the same choices would get mixed up.
        let is_first = who.as_ref().is_some_and(|who| !seen.contains(who));
        seen.extend(who.clone());
        let builder = UiBuilder::new()
            .id_salt(("herdr pane", pane.id))
            .max_rect(place);
        let mut ui = ui.new_child(builder);
        ui.set_clip_rect(place.intersect(ui.clip_rect()));
        View {
            pane,
            who,
            place,
            is_framed,
            is_first,
        }
        .show(app, &mut ui);
    }
    for edge in borders.into_iter().filter(|_| is_framed) {
        let [first, _] = divided(edge.area, edge.cut, edge.ratio);
        let grip = match edge.cut {
            Cut::Right => {
                Rect::from_min_max(first.right_top(), first.right_bottom()).expand2(vec2(4.5, 0.0))
            }
            Cut::Down => Rect::from_min_max(first.left_bottom(), first.right_bottom())
                .expand2(vec2(0.0, 4.5))
                .translate(vec2(0.0, 2.5)),
        };
        let id = Id::unique(("herdr border", edge.split));
        let is_upright = edge.cut == Cut::Right;
        if let Some(at) = border(ui, grip, id, "Border between panes", is_upright) {
            let part = (at - edge.area.min) / edge.area.size();
            let ratio = if is_upright { part.x } else { part.y };
            app.tab().root.set_ratio(edge.split, ratio);
            app.shifted();
        }
    }
    let ids: Vec<_> = panes.iter().map(|pane| pane.id).collect();
    app.herdr.heights.retain(|id, _| ids.contains(id));
}

/// Notes when the buttons of the cards come to another place.
fn note_places(app: &mut App, ui: &Ui, panes: &[Pane]) {
    let mut keys = Vec::new();
    for pane in panes {
        let space = app.space_id();
        let open = app.who_in(pane).map(|who| app.waits_of(&space, &who));
        let open = open.iter().flatten().map(key_of).collect::<Vec<_>>();
        keys.push((pane.id, open));
    }
    let bars = (app.inbox.takeovers().len(), app.strays().len());
    let (_, borders) = app.tab().root.places(ui.max_rect());
    let ratios: Vec<_> = borders
        .iter()
        .map(|border| (border.split, border.cut, border.ratio.to_bits()))
        .collect();
    let places = stamp((app.space_id(), keys, bars, ratios, app.herdr.is_small));
    if places != app.herdr.places {
        app.herdr.places = places;
        app.shifted();
    }
    if !cards::is_steady(app) {
        ui.ctx().request_repaint_after(SETTLED);
    }
}

/// One pane, as it is drawn now.
struct View<'a> {
    pane: &'a Pane,
    who: Option<Address>,
    place: Rect,
    is_framed: bool,
    /// It is the first that shows its agent, so the cards are here.
    is_first: bool,
}

impl View<'_> {
    fn show(&self, app: &mut App, ui: &mut Ui) {
        let (id, place) = (self.pane.id, self.place);
        let is_focused = app.tab().focus == id;
        let title = app.pane_title(self.pane);
        let focus = if is_focused { ", has the focus" } else { "" };
        let name = format!("Pane: {title}{focus}");
        let whole = ui.interact(place, Id::unique(("herdr pane", id)), Sense::hover());
        whole.widget_info(|| WidgetInfo::labeled(Role::Group, true, &name));
        let mut inside = place.shrink(1.0);
        if self.is_framed {
            inside.min.y += 5.0;
            frame(ui, inside, &app.pane_named(self.pane), is_focused);
            inside.min.y += 10.0;
            inside = inside.shrink2(vec2(4.0, 0.0));
            inside.max.y -= 4.0;
        } else {
            inside.min.y += 4.0;
        }
        self.drop_target(app, ui);
        if pressed_down(ui, place) && !is_focused {
            app.focus_pane(id, false);
        }
        let foot = theme::pressable(ui, LINE).min(inside.height());
        let (above, foot) = inside.split_top_bottom_at_y(inside.bottom() - foot);
        let written = match &self.who {
            Some(who) => self.agent(app, ui, above, who, &title),
            None => {
                chooser::show(app, ui, above, id);
                Rect::NOTHING
            }
        };
        self.foot(app, ui, foot, &title);
        let at = ui.input(|input| input.pointer.interact_pos());
        // In the text that is written, the right button is for the text.
        if right_clicked(ui, place)
            && app.herdr.menu.is_none()
            && let Some(at) = at.filter(|at| !written.contains(*at))
        {
            let menu = menus::of_pane(app, self.pane);
            app.open_menu(menu, at);
        }
    }

    /// Files can be dropped on every pane.
    fn drop_target(&self, app: &mut App, ui: &Ui) {
        let is_over = app.drag.position.is_some_and(|at| self.place.contains(at));
        if let Some(who) = self.who.as_ref().filter(|_| app.drag.active && is_over)
            && app.model.agent(who).is_some()
        {
            app.drag.target = Some(Recipient::Agent(who.clone()));
            let chosen = Palette::of(ui).selected;
            ui.painter()
                .rect_filled(self.place.shrink(4.0), 0.0, chosen);
        }
    }

    /// Returns where the Human writes.
    fn agent(&self, app: &mut App, ui: &mut Ui, area: Rect, who: &Address, title: &str) -> Rect {
        let id = self.pane.id;
        let is_known = app.model.agent(who).is_some();
        let (asked, prompt) = app.herdr.heights.get(&id).copied().unwrap_or((0.0, 30.0));
        let prompt = if is_known { prompt } else { 0.0 };
        let (above, line) = area.split_top_bottom_at_y((area.bottom() - prompt).max(area.top()));
        let most = (area.height() * MOST_ASKED).min(above.height());
        let (feed, cards) = above.split_top_bottom_at_y(above.bottom() - asked.min(most));
        self.take_keys(app, ui, is_known);
        self.feed(app, ui, feed, who, title);
        let now_asked = self.asked(app, ui, cards, who, title);
        let now_prompt = match is_known {
            true => prompt::show(app, ui, line, who, (id, self.place.height())),
            false => 0.0,
        };
        let is_same = (now_asked - asked).abs() < 0.5 && (now_prompt - prompt).abs() < 0.5;
        if !is_same {
            app.herdr.heights.insert(id, (now_asked, now_prompt));
            ui.ctx().request_repaint();
        }
        line
    }

    fn take_keys(&self, app: &mut App, ui: &Ui, is_known: bool) {
        let wanted = app.herdr.takes_keys(ui, self.pane.id);
        let Some((id, place)) = wanted else { return };
        let id = match place {
            Where::Best if is_known => prompt::id(id),
            _ => feed_id(id),
        };
        ui.memory_mut(|memory| memory.request_focus(id));
        ui.ctx().request_repaint();
    }

    fn feed(&self, app: &mut App, ui: &mut Ui, area: Rect, who: &Address, title: &str) {
        let id = feed_id(self.pane.id);
        let response = ui.interact(area, id, Sense::focusable_noninteractive());
        let name = format!("What {title} did");
        response.widget_info(|| WidgetInfo::labeled(Role::Document, true, &name));
        if pressed_down(ui, area) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        if response.has_focus() {
            scroll_with_keys(app, ui, id, who);
        }
        let ch = look::ch(ui);
        let mut inside = area.shrink2(vec2(ch, 0.0));
        inside.min.y += 2.0;
        let is_gone = app.model.agent(who).is_none();
        if is_gone {
            let (rest, buttons) = inside.split_top_bottom_at_fraction(0.75);
            inside = rest;
            self.gone(app, ui, buttons);
        }
        let builder = UiBuilder::new().id_salt("feed").max_rect(inside);
        let mut ui = ui.new_child(builder);
        ui.set_clip_rect(area.intersect(ui.clip_rect()));
        app.with_feed(who, |app| work::pane(app, &mut ui, who, title));
    }

    /// The agent has left, so the pane has no use for now.
    fn gone(&self, app: &mut App, ui: &mut Ui, area: Rect) {
        let mut ui = ui.new_child(UiBuilder::new().id_salt("gone").max_rect(area));
        ui.vertical_centered(|ui| {
            if ui.add(Button::new("Show another agent")).clicked() {
                app.herdr_act(Act::Another(self.pane.id));
            }
            if ui.add(Button::new("Close this pane")).clicked() {
                app.herdr_act(Act::ClosePane(Some(self.pane.id)));
            }
        });
    }

    /// What the agent asks, in the cards that are everywhere. They have a place
    /// of their own, so that news of the work never move the buttons. Returns
    /// how high they are.
    fn asked(&self, app: &mut App, ui: &mut Ui, area: Rect, who: &Address, title: &str) -> f32 {
        if !self.is_first {
            return 0.0;
        }
        let space = app.space_id();
        let open: Vec<InboxItem> = app.waits_of(&space, who);
        let all = std::mem::take(&mut app.talk.cards.ended);
        let (ended, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|ended| {
            matches!(&ended.item.event, Event::Dialog(dialog)
                if app.model.names.asker(&ended.item, &dialog.from) == *who)
        });
        let has_ended = !ended.is_empty();
        let mut height = 0.0;
        app.talk.cards.ended = ended;
        if has_ended || !open.is_empty() {
            let p = Palette::of(ui);
            let area = area.shrink2(vec2(look::ch(ui), 0.0));
            let line = area.with_max_y(area.top() + 1.0);
            ui.painter().rect_filled(line, 0.0, p.warn);
            let builder = UiBuilder::new()
                .id_salt("asked")
                .max_rect(area.with_min_y(line.max.y));
            let mut inner = ui.new_child(builder);
            inner.set_clip_rect(area.intersect(ui.clip_rect()));
            let shown = ScrollArea::vertical()
                .id_salt("asked")
                .auto_shrink([false, true])
                .show(&mut inner, |ui| {
                    ui.set_width((ui.available_width() - 6.0).max(0.0));
                    let is_steady = cards::is_steady(app);
                    let start = ui.cursor().min;
                    for (index, entry) in open.iter().enumerate() {
                        if index > 0 {
                            super::look::divider(ui);
                        }
                        ui.push_id(key_of(entry), |ui| home::card(app, ui, entry, false));
                    }
                    dialogs::ended(app, ui);
                    if !is_steady {
                        // It lies above the buttons and takes what is pressed.
                        let over = Rect::from_min_max(start, ui.min_rect().max);
                        let id = ui.scope_id().with("settling");
                        ui.interact(over, id, Sense::click_and_drag());
                    }
                });
            height = shown.content_size.y + 1.0;
            let name = format!("{title} waits for you");
            let id = ui.scope_id().with("asked name");
            let group = ui.interact(line, id, Sense::hover());
            group.widget_info(|| WidgetInfo::labeled(Role::Group, true, &name));
        }
        app.talk.cards.ended.extend(others);
        height
    }

    fn foot(&self, app: &mut App, ui: &mut Ui, area: Rect, title: &str) {
        let p = Palette::of(ui);
        let ch = look::ch(ui);
        let key = area
            .with_min_x(area.right() - super::parts::word_width(ui, icons::DOTS_THREE_VERTICAL));
        if menus::button(
            ui,
            key,
            icons::DOTS_THREE_VERTICAL,
            &format!("the pane {title}"),
        )
        .clicked()
        {
            let menu = menus::of_pane(app, self.pane);
            app.open_menu(menu, key.left_bottom());
        }
        let place = area.with_max_x(key.left()).with_min_x(area.left() + ch);
        let Some(who) = &self.who else {
            say(ui, place, &[bit("no agent yet", p.faint)]);
            return;
        };
        let agents = app.herdr.agents.clone();
        let space = app.space_id();
        let is_it = |agent: &&Agent| agent.room == space && agent.who == *who;
        let agent = agents.iter().find(is_it);
        let mut parts = Vec::new();
        if let Some(agent) = agent.filter(|a| !a.folder.is_empty() && area.width() >= NARROW) {
            let folder = one_line(&agent.folder, 200);
            parts.push(bit(folder, look::extra(ui).purple));
        }
        parts.push(bit(who.to_string(), p.accent));
        if let Some(agent) = agent {
            parts.push(bit(agent.state.word(), agent.state.color(ui)));
            if let Some(human) = &agent.human {
                parts.push(bit(format!("of {human}"), p.guest));
            }
        }
        if let Some((_, agent)) = app.model.agent(who) {
            let word = policy(app.model.reach(who, agent).policy)
                .word
                .to_lowercase();
            parts.push(bit(word, p.faint));
        }
        let mut line = Vec::new();
        for part in parts {
            if !line.is_empty() {
                line.push(bit(" › ", p.faint));
            }
            line.push(part);
        }
        say(ui, place, &line);
    }
}

/// The edge of a pane, with its title in it.
fn frame(ui: &Ui, inside: Rect, named: &Named, is_focused: bool) {
    let p = Palette::of(ui);
    let ch = look::ch(ui);
    let (width, color, word) = match is_focused {
        true => (2.0, p.accent, p.accent),
        false => (1.0, p.border, p.faint),
    };
    let edge = inside.shrink(if is_focused { 1.0 } else { 2.0 });
    ui.painter().rect_stroke(
        edge,
        CornerRadius::ZERO,
        Stroke::new(width, color),
        StrokeKind::Inside,
    );
    let least = pos2(inside.left() + 1.5 * ch, inside.top() - 7.0);
    let most = (inside.width() - 4.0 * ch).max(0.0);
    let place = Rect::from_min_size(
        least,
        vec2((named_width(ui, named) + 2.0 * ch).min(most), LINE),
    );
    ui.painter().rect_filled(place, 0.0, p.page);
    let text = place.shrink2(vec2(ch, 0.0)).expand2(vec2(1.0, 0.0));
    write_named(ui, text, named, word);
}
