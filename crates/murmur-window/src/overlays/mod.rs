//! Dialogs above the current view. Only one is open at a time.

pub mod accept;
mod address;
pub mod ask_first;
pub mod change;
pub mod confirm;
pub mod defaults;
pub mod files;
pub mod finder;
mod found;
pub mod help;
pub mod invite;
pub mod limits;
pub mod login;
pub mod members;
pub mod moving;
pub mod name;
pub mod net;
pub mod new_agent;
mod new_agent_allow;
mod new_agent_asks;
mod new_agent_folders;
mod new_agent_form;
mod new_agent_goes;
pub mod pair;
pub mod permit;
pub mod picture;
pub mod pin;
pub mod problem;
pub mod rename;
pub mod room;
mod room_first;
mod room_found;
pub mod router;
pub mod task;
mod task_fields;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Id, Key, Label, Margin, Modal, Response, RichText,
    Stroke, Ui, Vec2,
};

use murmur_proto::{Attachment, EntryId, Failure};

use crate::{
    app::App,
    icons,
    kit::{self, icon_button},
    names::Renames,
    text,
    theme::{self, Palette},
    views::{plane_now, takeovers},
};

pub enum Overlay {
    Help,
    Finder(finder::Finder),
    Files(files::FilePicker),
    Router(router::Unaddressed),
    Task(Box<task::TaskSheet>),
    NewAgent(Box<new_agent::NewAgent>),
    /// Plane, with what the sheet keeps.
    Disconnect(kit::Asking),
    Rename(rename::Rename),
    Room(Box<room::RoomEdit>),
    Members(members::Members),
    Move(Box<moving::MoveSheet>),
    Default(defaults::DefaultEdit),
    Change(Box<change::Sheet>),
    AskFirst(Box<ask_first::AskFirst>),
    Limits(limits::LimitsEdit),
    Net(net::NetEdit),
    Pair(pair::Pair),
    Permit(Box<permit::Permit>),
    /// A picture of a message, large.
    Picture(Attachment),
    Pin(pin::PinPrompt),
    LogIn(login::LogIn),
    Problem(problem::Problem),
    Confirm(confirm::Confirm),
    Invite(invite::Invite),
    Accept(accept::Accept),
    Name(name::Name),
    Herdr(crate::herdr::dialogs::Dialog),
    /// A request to move a role, which it closes with.
    Takeover(EntryId),
}

/// Whether a dialog stays open.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Stay,
    Close,
}

impl Overlay {
    pub fn discard(count: usize) -> Self {
        Self::Confirm(confirm::Confirm::quit(count))
    }

    /// Keeps the dialog about the same agent when its name changes.
    pub fn renamed(&mut self, renames: &Renames) {
        match self {
            Self::Files(picker) => picker.renamed(renames),
            Self::Pin(pin) => pin.renamed(renames),
            Self::Permit(sheet) => sheet.renamed(renames),
            Self::Move(sheet) => sheet.renamed(renames),
            _ => {}
        }
    }

    fn holds_secret(&self) -> bool {
        if let Self::NewAgent(sheet) = self {
            return sheet.asks_secret();
        }
        matches!(
            self,
            Self::Pin(_)
                | Self::LogIn(_)
                | Self::Permit(_)
                | Self::Move(_)
                | Self::Net(_)
                | Self::Invite(_)
                | Self::Accept(_)
                | Self::Room(_)
                | Self::Default(_)
        )
    }

    fn width(&self) -> f32 {
        match self {
            Self::Help => 820.0,
            Self::Picture(_) => 1000.0,
            Self::Herdr(dialog) => dialog.width(),
            Self::Net(_)
            | Self::Confirm(_)
            | Self::Pair(_)
            | Self::Pin(_)
            | Self::LogIn(_)
            | Self::Default(_)
            | Self::Name(_)
            | Self::Rename(_)
            | Self::Limits(_) => 420.0,
            _ => 540.0,
        }
    }
}

/// Around the contents of a dialog.
const PAD: f32 = 20.0;

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut overlay) = app.overlay.take() else {
        return;
    };
    let screen = ctx.content_rect();
    let popup = egui::Popup::is_any_open(ctx);
    let id = Id::unique("overlay");
    // What is typed there changes how much is found, so its upper edge stays.
    let area = match overlay {
        Overlay::Finder(_) | Overlay::Router(_) => {
            let top = (screen.height() * 0.14).min(140.0);
            Modal::default_area(id).anchor(Align2::CENTER_TOP, Vec2::new(0.0, top))
        }
        _ => Modal::default_area(id),
    };
    let modal = above(ctx, id, area, overlay.width(), |ui| {
        contents(&mut overlay, app, ui)
    });
    let escaped = !popup && ctx.input(|input| input.key_pressed(Key::Escape));
    let close = modal.inner == Next::Close || escaped || modal.backdrop_response.clicked();
    if overlay.holds_secret() {
        pin::forget(ctx);
    }
    let overlay = match close {
        true => overlay,
        false => match permit::keep_below(app, overlay) {
            Some(overlay) => overlay,
            None => return,
        },
    };
    match overlay {
        Overlay::Pin(pin) if close => pin.cancelled(app),
        Overlay::LogIn(login) if close => login.cancelled(app),
        Overlay::Permit(sheet) if close => sheet.close(app),
        // They were part of writing the message, which goes on.
        Overlay::Finder(finder)
            if close && finder.is_part_of_message() && app.router.choice.is_some() =>
        {
            app.back_to_message()
        }
        Overlay::Files(picker) if close && picker.is_part_of_message() => app.back_to_message(),
        // A dialog may have opened another one.
        _ if close || app.overlay.is_some() => {}
        overlay => app.overlay = Some(overlay),
    }
}

/// What a sheet leaves free above it, for what `shell` says there.
const NOTE: f32 = 60.0;

/// A dialog above everything else: a sheet from below on a narrow window, and in
/// the middle of a wide one, for which `area` is.
fn above<R>(
    ctx: &egui::Context,
    id: Id,
    area: egui::Area,
    width: f32,
    contents: impl FnOnce(&mut Ui) -> R,
) -> egui::ModalResponse<R> {
    let screen = ctx.content_rect();
    let is_narrow = theme::is_narrow(ctx);
    // As a sheet it is as wide as the window, up to a width that can be read.
    let sheet = screen.width().min(theme::WIDEST) - 2.0 * PAD;
    let (area, width, tallest) = match is_narrow {
        true => {
            let below = Modal::default_area(id).anchor(Align2::CENTER_BOTTOM, Vec2::ZERO);
            let tallest = (screen.height() * 0.92).min(screen.height() - NOTE);
            (below, sheet, tallest - 2.0 * PAD)
        }
        false => {
            let width = width.min(screen.width() - 56.0 - 2.0 * PAD);
            (area, width, screen.height() - 2.0 * NOTE - 2.0 * PAD)
        }
    };
    let shade = match ctx.global_style().visuals.dark_mode {
        true => Color32::from_black_alpha(153),
        false => Color32::from_rgba_unmultiplied(0x14, 0x17, 0x1e, 82),
    };
    Modal::new(id)
        .area(area)
        .backdrop_color(shade)
        .frame(Frame::NONE)
        .show(ctx, |ui| {
            let p = Palette::of(ui);
            let mut round = CornerRadius::same(theme::DIALOG);
            if is_narrow {
                (round.sw, round.se) = (0, 0);
            }
            let edge = match crate::herdr::look::is_on(ui) {
                true => Stroke::new(1.0, crate::herdr::look::edge(ui)),
                false => Stroke::NONE,
            };
            Frame::new()
                .fill(p.card)
                .stroke(edge)
                .corner_radius(round)
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(Margin::same(PAD as i8))
                .show(ui, |ui| {
                    ui.set_width(width);
                    // A centred area offers only the space below its corner.
                    ui.set_max_height(tallest);
                    ui.spacing_mut().item_spacing.y = 12.0;
                    contents(ui)
                })
                .inner
        })
}

/// A dialog of its own for something to decide, such as `kit::Ask`. Returns also
/// whether it was left with Escape or by a click beside it.
pub fn sheet<R>(ctx: &egui::Context, contents: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let popup = egui::Popup::is_any_open(ctx);
    let id = Id::unique("sheet");
    let shown = above(ctx, id, Modal::default_area(id), 540.0, contents);
    let escaped = !popup && ctx.input(|input| input.key_pressed(Key::Escape));
    (shown.inner, escaped || shown.backdrop_response.clicked())
}

fn contents(overlay: &mut Overlay, app: &mut App, ui: &mut Ui) -> Next {
    match overlay {
        Overlay::Help => help::show(app, ui),
        Overlay::Finder(finder) => finder.show(app, ui),
        Overlay::Files(picker) => picker.show(app, ui),
        Overlay::Router(message) => message.show(app, ui),
        Overlay::Task(sheet) => sheet.show(app, ui),
        Overlay::NewAgent(sheet) => sheet.show(app, ui),
        Overlay::Disconnect(asking) => plane_now::disconnect(app, ui, asking),
        Overlay::Rename(rename) => rename.show(app, ui),
        Overlay::Room(edit) => edit.show(app, ui),
        Overlay::Members(members) => members.show(app, ui),
        Overlay::Move(sheet) => sheet.show(app, ui),
        Overlay::Default(edit) => edit.show(app, ui),
        Overlay::Change(sheet) => sheet.show(app, ui),
        Overlay::AskFirst(ask) => ask.show(app, ui),
        Overlay::Limits(edit) => edit.show(app, ui),
        Overlay::Net(edit) => edit.show(app, ui),
        Overlay::Pair(pair) => pair.show(app, ui),
        Overlay::Permit(sheet) => sheet.show(app, ui),
        Overlay::Picture(file) => picture::show(app, ui, file),
        Overlay::Pin(pin) => pin.show(app, ui),
        Overlay::LogIn(login) => login.show(app, ui),
        Overlay::Problem(problem) => problem.show(app, ui),
        Overlay::Confirm(confirm) => confirm.show(app, ui),
        Overlay::Invite(invite) => invite.show(app, ui),
        Overlay::Accept(accept) => accept.show(app, ui),
        Overlay::Name(name) => name.show(app, ui),
        Overlay::Herdr(dialog) => dialog.show(app, ui),
        Overlay::Takeover(request) => takeovers::overlay(app, ui, *request),
    }
}

/// Holding the key that opened a dialog chooses nothing in it.
pub fn is_entered(input: &egui::InputState) -> bool {
    input.events.iter().any(|event| {
        let egui::Event::Key {
            key,
            pressed,
            repeat,
            ..
        } = event
        else {
            return false;
        };
        *key == Key::Enter && *pressed && !*repeat
    })
}

/// The title of a dialog. Returns true if its close button was pressed.
pub fn title(ui: &mut Ui, title: &str) -> bool {
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let close = icon_button(ui, icons::X, "Close (Escape)").clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                kit::text(ui, title, theme::bold(theme::PAGE), None);
            });
            close
        })
    })
}

/// The same with all of its words, for what must be read before it is allowed.
pub fn whole_title(ui: &mut Ui, title: &str) -> bool {
    let size = theme::control(ui);
    ui.horizontal_top(|ui| {
        let width = ui.available_width() - size - 8.0;
        let down = egui::Layout::top_down(egui::Align::Min);
        let words = ui.allocate_ui_with_layout(Vec2::new(width, size), down, |ui| {
            let font = theme::bold(theme::PAGE);
            // Its first line is beside the button.
            let line = ui.fonts_mut(|fonts| fonts.row_height(&font));
            ui.add_space((size - line) / 2.0);
            let words = RichText::new(title).font(font);
            ui.add(Label::new(words).wrap()).rect.width()
        });
        ui.add_space(width - words.inner);
        icon_button(ui, icons::X, "Close (Escape)").clicked()
    })
    .inner
}

/// Why the last attempt failed.
pub fn failure_lines(ui: &mut Ui, failure: &Failure) {
    let line = format!("{} [{}]", text::clean(&failure.message), failure.code);
    let color = Palette::of(ui).bad;
    let line = RichText::new(line).font(theme::medium(theme::BODY));
    ui.add(Label::new(line.color(color)).wrap());
    kit::note(ui, format!("Why: {}", text::clean(&failure.why)));
    kit::note(ui, format!("Fix: {}", text::clean(&failure.fix)));
}

/// The end of a dialog: whether the button was pressed, or Cancel.
fn buttons(ui: &mut Ui, label: &str, blocked: Option<&str>) -> (bool, Next) {
    ui.add_space(4.0);
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let button = kit::Button::new(label).primary().blocked(blocked);
            let pressed = ui.add(button).clicked();
            let next = match ui.add(kit::Button::new("Cancel")).clicked() {
                true => Next::Close,
                false => Next::Stay,
            };
            (pressed, next)
        })
    })
}

/// Gives the focus to the first field of a dialog once.
fn focus_once(done: &mut bool, response: &Response) {
    if !std::mem::replace(done, true) {
        response.request_focus();
    }
}

/// Moves a selection with the arrow keys, which the text field does not use.
fn arrows(ui: &Ui, selected: &mut usize, count: usize) -> bool {
    let pressed = |key| ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
    let last = count.saturating_sub(1);
    let before = *selected;
    if pressed(Key::ArrowDown) {
        *selected += 1;
    }
    if pressed(Key::ArrowUp) {
        *selected = selected.saturating_sub(1);
    }
    *selected = (*selected).min(last);
    *selected != before
}
