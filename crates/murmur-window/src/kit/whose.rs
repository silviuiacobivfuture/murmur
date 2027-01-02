//! An agent and its machine, on one line or on two.

use std::sync::Arc;

use eframe::egui::{
    Color32, FontId, Galley, Rect, Response, Role, Sense, TextFormat, Ui, Vec2, WidgetInfo, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

use crate::{
    herdr::look,
    icons,
    theme::{self, Palette},
    whose::{Named, Place},
};

/// Between the title and the machine.
const GAP: f32 = 8.0;
/// Between an icon and its word.
const NEAR: f32 = 4.0;
/// What is left of a title beside a machine with a very long name.
const LEAST: f32 = 42.0;
const TITLE_LINE: f32 = 20.0;
const MARK_LINE: f32 = 18.0;

/// Whether two lines are better than a cut one: on a phone, and in a pane.
pub fn is_tight(ui: &Ui) -> bool {
    theme::is_small(ui) || look::is_on(ui)
}

/// The icon of a machine, which tells this one from the others.
pub fn machine_icon(is_this: bool) -> &'static str {
    match is_this {
        true => icons::DESKTOP,
        false => icons::LAPTOP,
    }
}

pub(super) fn cut(ui: &Ui, text: &str, font: &FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob {
        wrap: TextWrapping::truncate_at_width(width.max(0.0)),
        ..LayoutJob::default()
    };
    job.append(text, 0.0, TextFormat::simple(font.clone(), color));
    ui.painter().layout_job(job)
}

/// The parts of a machine, laid out from left to right.
struct Mark {
    parts: Vec<Arc<Galley>>,
    width: f32,
    words: String,
}

impl Mark {
    fn new(ui: &Ui, place: &Place, font: &FontId, color: Color32, width: f32) -> Self {
        let icon = machine_icon(place.is_this);
        let icon = cut(
            ui,
            icon,
            &theme::icon(theme::ICON_SMALL),
            color,
            f32::INFINITY,
        );
        let room = width - icon.size().x - NEAR;
        let machine = match &place.agent {
            Some(_) => format!("@{}", place.machine),
            None => place.machine.clone(),
        };
        // Of two long names, each is cut.
        let agent = place.agent.as_ref().map_or(0.0, |agent| {
            cut(ui, agent, font, color, f32::INFINITY).size().x
        });
        let machine = cut(ui, &machine, font, color, room - agent.min(room * 0.4));
        let mut parts = vec![icon];
        if let Some(agent) = &place.agent {
            parts.push(cut(ui, agent, font, color, room - machine.size().x));
        }
        parts.push(machine);
        Self {
            width: parts.iter().map(|part| part.size().x).sum::<f32>() + NEAR,
            words: place.words(),
            parts,
        }
    }

    fn paint(self, ui: &Ui, rect: Rect) {
        let mut left = rect.left();
        for (index, part) in self.parts.into_iter().enumerate() {
            let at = pos2(left, rect.center().y - part.size().y / 2.0);
            left += part.size().x + if index == 0 { NEAR } else { 0.0 };
            ui.painter().galley(at, part, Color32::PLACEHOLDER);
        }
    }

    fn name(&self, response: &Response) {
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &self.words));
    }
}

/// Where something is, in a line of its own or after other words.
pub fn place_mark(ui: &mut Ui, place: &Place) -> Response {
    let color = Palette::of(ui).soft;
    let font = theme::medium(theme::SMALL);
    let mark = Mark::new(ui, place, &font, color, ui.available_width());
    let (rect, response) = ui.allocate_exact_size(vec2(mark.width, MARK_LINE), Sense::hover());
    mark.name(&response);
    mark.paint(ui, rect);
    response
}

/// The title of an agent with its machine beside it, or below it where a small
/// window has no room. `after` goes on after the title, such as "asks you".
pub fn agent_name(ui: &mut Ui, named: &Named, font: FontId, after: &str) -> Response {
    let color = Palette::of(ui).text;
    name_in(ui, named, font, after, color)
}

/// The same with the title in a colour.
pub(super) fn name_in(
    ui: &mut Ui,
    named: &Named,
    font: FontId,
    after: &str,
    color: Color32,
) -> Response {
    let p = Palette::of(ui);
    let most = ui.available_width();
    let rest = (!after.is_empty()).then(|| cut(ui, after, &font, p.text, most));
    let taken = rest.as_ref().map_or(0.0, |rest| rest.size().x + NEAR);
    let title = |ui: &Ui, width: f32| cut(ui, &named.title, &font, color, width - taken);
    let Some(place) = &named.place else {
        let title = title(ui, most);
        let size = vec2(title.size().x + taken, title.size().y);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        write(ui, rect, title, rest);
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &named.title));
        return response;
    };
    if named.is_address() {
        // Without a title of its own, the name is not written twice.
        let mark = Mark::new(ui, place, &font, color, most - taken);
        let (rect, response) =
            ui.allocate_exact_size(vec2(mark.width + taken, TITLE_LINE), Sense::hover());
        let after = pos2(rect.left() + mark.width + NEAR, rect.top());
        mark.name(&response);
        mark.paint(ui, rect);
        if let Some(rest) = rest {
            let top = rect.center().y - rest.size().y / 2.0;
            ui.painter().galley(pos2(after.x, top), rest, p.text);
        }
        return response;
    }
    let small = theme::medium(theme::SMALL);
    let whole = title(ui, f32::INFINITY);
    let mark = Mark::new(ui, place, &small, p.soft, most);
    let is_beside = whole.size().x + taken + GAP + mark.width <= most;
    if is_tight(ui) && !is_beside {
        let height = whole.size().y.max(TITLE_LINE);
        let title = title(ui, most);
        let width = (title.size().x + taken).max(mark.width);
        let size = Vec2::new(width, height + MARK_LINE);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        let (above, below) = rect.split_top_bottom_at_y(rect.top() + height);
        name(ui, &response, above, &named.title);
        write(ui, above, title, rest);
        mark.name(&ui.interact(below, response.id.with("place"), Sense::hover()));
        mark.paint(ui, below);
        return response;
    }
    let room = most - taken - GAP - LEAST;
    let mark = Mark::new(ui, place, &small, p.soft, room);
    let title = title(ui, most - GAP - mark.width);
    let left = title.size().x + taken;
    let size = vec2(left + GAP + mark.width, title.size().y.max(MARK_LINE));
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let (before, beside) = rect.split_left_right_at_x(rect.left() + left + GAP);
    name(ui, &response, before, &named.title);
    write(ui, before, title, rest);
    mark.name(&ui.interact(beside, response.id.with("place"), Sense::hover()));
    mark.paint(ui, beside);
    response
}

/// Lets screen readers read the title apart from the machine.
fn name(ui: &Ui, whole: &Response, place: Rect, title: &str) {
    let part = ui.interact(place, whole.id.with("title"), Sense::hover());
    part.widget_info(|| WidgetInfo::labeled(Role::Label, true, title));
}

fn write(ui: &Ui, rect: Rect, title: Arc<Galley>, rest: Option<Arc<Galley>>) {
    let color = Palette::of(ui).text;
    let mut left = rect.left();
    for part in std::iter::once(title).chain(rest) {
        let at = pos2(left, rect.center().y - part.size().y / 2.0);
        left += part.size().x + NEAR;
        ui.painter().galley(at, part, color);
    }
}
