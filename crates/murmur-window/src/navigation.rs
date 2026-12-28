//! The way to every view, and the state of the connection.

use eframe::egui::{
    Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, Panel, Pos2, Rect, Role,
    Sense, Stroke, Ui, Vec2, WidgetInfo,
};

use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Row, icon_button, row},
    model::Connection,
    overlays::{Overlay, finder::Finder},
    theme::{self, Palette, RADIUS, Tone},
    views,
};

/// Height of the navigation of a small window.
const BOTTOM: f32 = 54.0;

/// Shows only icons if it is narrow.
pub fn show(app: &mut App, ui: &mut Ui, narrow: bool) {
    if !narrow {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                views::places::title(app, ui);
                connection(app, ui);
            });
        });
        ui.add_space(10.0);
    } else {
        views::places::small(app, ui);
    }
    ui.spacing_mut().item_spacing.y = 2.0;
    for (index, view) in View::TABS.into_iter().enumerate() {
        let count = Count::of(app, view);
        let label = count.label(view);
        let selected = app.view.tab() == view;
        let line = Row {
            id: Id::unique(("view", index)),
            height: theme::pressable(ui, 36.0),
            selected,
            bleed: 0.0,
            name: &label,
        };
        let response = row(ui, &line, |ui| {
            if narrow {
                // The row has 10 pixels at each side.
                ui.add_space((ui.available_width() - 18.0) / 2.0);
            }
            let tone = if selected { Tone::Accent } else { Tone::Plain };
            kit::icon(ui, view.icon(), 18.0, tone);
            if narrow {
                return;
            }
            let color = if selected { None } else { Some(Tone::Plain) };
            kit::text(ui, view.name(), theme::medium(theme::BODY), color);
            if count.number > 0 {
                let p = Palette::of(ui);
                let (number, tone) = (count.number.to_string(), count.tone());
                kit::right(ui, |ui| counter(ui, &number, on(&p, tone), p.tone(tone)));
            }
        });
        if narrow {
            let center = response.rect.right_top() + Vec2::new(-9.0, 9.0);
            bubble(ui, center, count.number, count.tone());
        }
        let tip = format!("{label} (Ctrl+{})", index + 1);
        if response.on_hover_text(tip).clicked() {
            app.go_to_tab(view);
        }
    }
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if narrow {
            if icon_button(ui, icons::KEYBOARD, "Keyboard shortcuts (F1)").clicked() {
                app.overlay = Some(Overlay::Help);
            }
            if icon_button(ui, icons::MAGNIFYING_GLASS, "Go to (Ctrl+K)").clicked() {
                app.overlay = Some(Overlay::Finder(Finder::go_to()));
            }
            return;
        }
        let help = Button::new("Shortcuts")
            .icon(icons::KEYBOARD)
            .bare()
            .tip("F1");
        if ui.add(help).clicked() {
            app.overlay = Some(Overlay::Help);
        }
        let find = Button::new("Go to")
            .icon(icons::MAGNIFYING_GLASS)
            .bare()
            .tip("Ctrl+K");
        if ui.add(find).clicked() {
            app.overlay = Some(Overlay::Finder(Finder::go_to()));
        }
    });
}

/// The navigation of a window that is as small as a phone, with names.
pub fn at_bottom(app: &mut App, ui: &mut Ui) {
    let p = Palette::of(ui);
    Panel::bottom("tabs")
        .exact_size(BOTTOM)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(p.side)
                .inner_margin(Margin::symmetric(4, 0)),
        )
        .show(ui, |ui| {
            let all = ui.max_rect().expand2(Vec2::new(4.0, 0.0));
            ui.painter()
                .hline(all.x_range(), all.top() + 0.5, Stroke::new(1.0, p.line));
            let size = Vec2::new(ui.available_width() / View::TABS.len() as f32, BOTTOM);
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.horizontal(|ui| {
                for (index, view) in View::TABS.into_iter().enumerate() {
                    if tab(app, ui, size, index, view) {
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
    let selected = app.view.tab() == view;
    let (_, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, Id::unique(("view", index)), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, selected, &label));
    let painter = ui.painter();
    if selected {
        // A bar as well as a colour marks the selection.
        let mut bar = rect.shrink2(Vec2::new(rect.width() * 0.28, 0.0));
        bar.set_height(3.0);
        painter.rect_filled(bar, CornerRadius::same(2), p.accent);
    } else if response.hovered() {
        painter.rect_filled(rect.shrink(4.0), CornerRadius::same(RADIUS), p.raised);
    }
    let (icon, word) = match selected {
        true => (p.accent, p.text),
        false => (p.soft, p.soft),
    };
    let center = rect.center_top();
    let middle = Align2::CENTER_CENTER;
    let place = center + Vec2::new(0.0, 19.0);
    painter.text(place, middle, view.icon(), theme::icon(20.0), icon);
    let place = center + Vec2::new(0.0, 40.0);
    painter.text(place, middle, view.name(), theme::medium(11.5), word);
    bubble(
        ui,
        center + Vec2::new(13.0, 12.0),
        count.number,
        count.tone(),
    );
    kit::focus_ring(ui, &response, RADIUS);
    response.clicked()
}

/// How much a view has for the Human, and what that is.
struct Count {
    number: usize,
    what: &'static str,
    /// Agents stand still because of it.
    urgent: bool,
}

impl Count {
    fn of(app: &App, view: View) -> Self {
        let (number, what, urgent) = match view {
            View::Home => match app.inbox.open().len() {
                0 => (app.inbox.new_answers().len(), "new", false),
                waiting => (waiting, "waiting", true),
            },
            View::Clipboard => (app.model.active_transfers(), "moving", false),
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

    fn tone(&self) -> Tone {
        if self.urgent {
            Tone::Warn
        } else {
            Tone::Accent
        }
    }
}

/// What is written on a count of this colour.
fn on(p: &Palette, tone: Tone) -> Color32 {
    match tone {
        Tone::Accent => p.on_accent,
        _ => p.side,
    }
}

/// A number on the corner of an icon.
pub fn bubble(ui: &Ui, center: Pos2, count: usize, tone: Tone) {
    if count == 0 {
        return;
    }
    let p = Palette::of(ui);
    let count = count.min(99).to_string();
    let painter = ui.painter();
    let number = painter.layout_no_wrap(count, theme::bold(10.0), on(&p, tone));
    let size = Vec2::new((number.size().x + 6.0).max(16.0), 16.0);
    let rect = Rect::from_center_size(center, size);
    painter.rect_filled(rect, CornerRadius::same(8), p.tone(tone));
    painter.galley(center - number.size() / 2.0, number, p.side);
}

/// The same in a line, also for a count that may be higher.
pub fn counter(ui: &mut Ui, count: &str, color: Color32, fill: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(count.to_owned(), theme::bold(11.5), color);
    let size = Vec2::new((galley.size().x + 12.0).max(20.0), 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

fn connection(app: &App, ui: &mut Ui) {
    let (glyph, word, tone) = match &app.model.connection {
        Connection::Online => (icons::CHECK_CIRCLE, "Connected", Tone::Good),
        Connection::Connecting => (icons::HOURGLASS, "Connecting", Tone::Plain),
        Connection::Offline(_) => (icons::PLUGS, "Disconnected", Tone::Bad),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        kit::icon(ui, glyph, theme::ICON_SMALL, tone);
        kit::text(ui, word, theme::regular(theme::SMALL), Some(tone));
    });
}
