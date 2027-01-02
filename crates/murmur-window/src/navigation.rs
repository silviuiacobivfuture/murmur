//! The ways to the views: a list at the side, or five of them at the bottom of a
//! narrow window, with the others under More.

use eframe::egui::{
    Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, Panel, Pos2, Rect, Role,
    Sense, Ui, Vec2, WidgetInfo,
};

use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Row, row},
    model::Connection,
    overlays::{Overlay, finder::Finder},
    theme::{self, Palette, RADIUS, Tone},
    views,
};

/// The width of the list at the side, and the height of the one at the bottom.
pub const SIDE: f32 = 224.0;
const BOTTOM: f32 = 58.0;

pub fn at_side(app: &mut App, ui: &mut Ui) {
    kit::indented(ui, kit::PADDING, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        views::places::title(app, ui);
        crate::shell::this_machine(app, ui);
        connection(app, ui);
    });
    ui.add_space(12.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    for (index, view) in View::TABS.into_iter().enumerate() {
        if view.begins() {
            ui.add_space(12.0);
        }
        if line(app, ui, index, view) {
            app.go_to_tab(view);
        }
    }
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        let help = Button::new("Shortcuts").icon(icons::KEYBOARD).key("?");
        if ui.add(help.named("Help and keyboard shortcuts")).clicked() {
            app.overlay = Some(Overlay::Help);
        }
        let find = Button::new("Go to").icon(icons::MAGNIFYING_GLASS);
        if ui.add(find.key("Ctrl+K")).clicked() {
            app.overlay = Some(Overlay::Finder(Finder::go_to()));
        }
        crate::shell::lock(app, ui, false);
    });
}

fn line(app: &App, ui: &mut Ui, index: usize, view: View) -> bool {
    let count = Count::of(app, view);
    let label = count.label(view);
    let selected = app.view.tab() == view;
    let line = Row {
        id: Id::unique(("view", index)),
        height: 44.0,
        selected,
        bleed: 0.0,
        name: &label,
    };
    let response = row(ui, &line, |ui| {
        let tone = if selected { Tone::Accent } else { Tone::Plain };
        kit::icon(ui, view.icon(), theme::ICON_LIST, tone);
        kit::text(ui, view.name(), theme::medium(theme::BODY), None);
        if count.number > 0 {
            let number = count.number.to_string();
            let (color, fill) = match count.urgent {
                true => count.colors(ui),
                false => (Palette::of(ui).accent, Color32::TRANSPARENT),
            };
            kit::right(ui, |ui| kit::count(ui, &number, color, fill));
        }
    });
    let command = if app.prefs.has_letters() { "" } else { "Ctrl+" };
    let tip = format!("{label} ({command}{})", index + 1);
    kit::tip(response, &tip).clicked()
}

/// Five of them with their names, for a thumb.
pub fn at_bottom(app: &mut App, ui: &mut Ui) {
    let p = Palette::of(ui);
    let side = Margin::symmetric(4, 0);
    Panel::bottom("tabs")
        .exact_size(BOTTOM)
        .show_separator_line(false)
        .frame(Frame::new().fill(p.side).inner_margin(side))
        .show(ui, |ui| {
            let all = ui.available_width();
            let width = (all / View::BELOW.len() as f32).min(140.0);
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.horizontal(|ui| {
                ui.add_space((all - width * View::BELOW.len() as f32) / 2.0);
                for (index, view) in View::BELOW.into_iter().enumerate() {
                    if tab(app, ui, Vec2::new(width, BOTTOM), index, view) {
                        app.go_to_tab(view);
                    }
                }
            });
        });
}

fn tab(app: &App, ui: &mut Ui, size: Vec2, index: usize, view: View) -> bool {
    let p = Palette::of(ui);
    let count = Count::of(app, view);
    let label = count.label(view);
    let selected = app.view.below() == view;
    let (_, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, Id::unique(("view", index)), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, selected, &label));
    let painter = ui.painter();
    let (icon, word) = match selected {
        true => (p.accent, p.text),
        false => (p.soft, p.soft),
    };
    let center = rect.center_top();
    let middle = Align2::CENTER_CENTER;
    let place = center + Vec2::new(0.0, 20.0);
    painter.text(place, middle, view.icon(), theme::icon(24.0), icon);
    let place = center + Vec2::new(0.0, 44.0);
    let size = if size.x < 70.0 { 12.0 } else { theme::SMALL };
    painter.text(place, middle, view.name(), theme::medium(size), word);
    let colors = count.colors(ui);
    bubble(ui, center + Vec2::new(22.0, 13.0), count.number, colors);
    kit::focus_ring(ui, &response, RADIUS);
    response.clicked()
}

/// All that waits for an answer, also in rooms of other people.
fn open(app: &App) -> usize {
    let own = app.inbox.open().len() + views::takeovers::entries(app).len();
    own + app.shares.count()
}

/// How much a view has for the Human, and what that is.
pub struct Count {
    pub number: usize,
    pub what: &'static str,
    /// Agents stand still because of it.
    urgent: bool,
}

impl Count {
    pub fn of(app: &App, view: View) -> Self {
        let (number, what, urgent) = match view {
            View::Home => match open(app) {
                0 => (app.inbox.new_answers().len(), "new", false),
                waiting => (waiting, "waiting", true),
            },
            View::Messages => (app.persons_unread(), "new", false),
            View::Clipboard | View::More => (app.model.active_transfers(), "moving", false),
            _ => (0, "", false),
        };
        Self {
            number,
            what,
            urgent,
        }
    }

    fn label(&self, view: View) -> String {
        match self.number {
            0 => view.name().to_owned(),
            number => format!("{}, {number} {}", view.name(), self.what),
        }
    }

    /// Of its number, and of what is behind it.
    fn colors(&self, ui: &Ui) -> (Color32, Color32) {
        let p = Palette::of(ui);
        match self.urgent {
            true => (p.on_accent, p.warn),
            false => (p.on_accent, p.accent),
        }
    }
}

/// A number on the corner of an icon.
fn bubble(ui: &Ui, center: Pos2, count: usize, (color, fill): (Color32, Color32)) {
    if count == 0 {
        return;
    }
    let count = count.min(99).to_string();
    let painter = ui.painter();
    let number = painter.layout_no_wrap(count, theme::bold(theme::SMALL), color);
    let size = Vec2::new((number.size().x + 10.0).max(18.0), 18.0);
    let rect = Rect::from_center_size(center, size);
    painter.rect_filled(rect, CornerRadius::same(9), fill);
    painter.galley(center - number.size() / 2.0, number, color);
}

/// Said only while it is not as it should be.
fn connection(app: &App, ui: &mut Ui) {
    let (glyph, word, tone) = match &app.model.connection {
        Connection::Online => return,
        Connection::Connecting => (icons::HOURGLASS, "Connecting", Tone::Plain),
        Connection::Offline(_) => (icons::PLUGS, "Disconnected", Tone::Bad),
    };
    kit::badge(ui, glyph, word, tone);
}
