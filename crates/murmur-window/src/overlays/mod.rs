//! Dialogs above the current view. Only one is open at a time.

pub mod accept;
mod address;
pub mod afar;
mod afar_keys;
mod afar_words;
pub mod around;
pub mod ask_first;
mod back;
pub mod backup;
pub mod bounds;
pub mod change;
pub mod confirm;
pub mod defaults;
pub mod dismiss;
mod elsewhere;
pub mod files;
pub mod finder;
pub mod folders;
pub mod found;
pub mod give;
pub mod guest_edit;
pub mod help;
mod help_keys;
pub mod invite;
mod keys;
mod length;
pub mod limits;
pub mod login;
pub mod members;
pub mod moving;
pub mod name;
pub mod net;
pub mod net_move;
pub mod new_agent;
mod new_agent_allow;
mod new_agent_asks;
mod new_agent_folders;
mod new_agent_form;
mod new_agent_goes;
pub mod on_phone;
pub mod own;
mod parts;
pub mod permit;
pub mod pin;
pub mod problem;
pub mod rename;
pub mod room;
mod room_first;
mod room_found;
pub mod router;
pub mod share_text;
pub mod task;
mod task_fields;
pub mod task_plan;
mod task_times;
pub mod template_file;
pub mod timed;
pub mod tune;
pub mod wish;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Id, Key, Margin, Modal, Stroke, Ui, Vec2,
};
use murmur_proto::PhoneId;

use keys::{arrows, focus_once};
use parts::buttons;

use crate::{
    app::App,
    names::Renames,
    theme::{self, Palette},
    viewer,
    views::{plane_accounts, serving},
};

pub use self::{
    back::{opens, show},
    parts::{explained, failure_lines, is_entered, title},
};

pub enum Overlay {
    Help,
    Finder(finder::Finder),
    Files(files::FilePicker),
    Router(router::Unaddressed),
    /// For a message that the router had, see `router_talk`.
    Elsewhere,
    Task(Box<task::TaskSheet>),
    NewAgent(Box<new_agent::NewAgent>),
    /// An account in Plane, which a room uses or that goes.
    Plane(Box<plane_accounts::Sheet>),
    Rename(rename::Rename),
    Room(Box<room::RoomEdit>),
    Members(members::Members),
    Move(Box<moving::MoveSheet>),
    /// A room, to another person.
    Give(Box<give::Give>),
    /// An agent that people ask each other for.
    Wish(Box<wish::WishSheet>),
    /// People on the net, who share no room.
    Around(Box<around::AroundSheet>),
    /// An agent of somebody else.
    GuestEdit(Box<guest_edit::GuestEdit>),
    Default(defaults::DefaultEdit),
    Change(Box<change::Sheet>),
    AskFirst(Box<ask_first::AskFirst>),
    Afar(Box<afar::AfarEdit>),
    /// Where agents can start on a machine.
    Folders(Box<folders::Folders>),
    Limits(limits::LimitsEdit),
    /// How much agents may do.
    Bounds(Box<bounds::Bounds>),
    /// A rule that ends by itself.
    Timed(Box<timed::Timed>),
    /// The model and the effort of an agent.
    Tune(Box<tune::TuneSheet>),
    Net(net::NetEdit),
    NetMove(Box<net_move::MoveSheet>),
    OnPhone(on_phone::OnPhone),
    /// For the shared clipboard.
    ShareText(share_text::ShareText),
    Permit(Box<permit::Permit>),
    /// The files of a message, large.
    Viewer(Box<viewer::Viewer>),
    Pin(pin::PinPrompt),
    LogIn(login::LogIn),
    Own(Box<own::OwnSheet>),
    Backup(Box<backup::BackupSheet>),
    Problem(problem::Problem),
    Confirm(confirm::Confirm),
    /// For the lead of the room.
    Dismiss(dismiss::Dismiss),
    Invite(invite::Invite),
    Accept(accept::Accept),
    Name(name::Name),
    Template(Box<template_file::TemplateFile>),
    Herdr(crate::herdr::dialogs::Dialog),
    /// A device that signed in on the page, until the Human says whether it is theirs.
    Device(PhoneId),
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
            Self::Invite(sheet) => sheet.renamed(renames),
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
                | Self::Own(_)
                | Self::Backup(_)
                | Self::Permit(_)
                | Self::Move(_)
                | Self::Give(_)
                | Self::Wish(_)
                | Self::Around(_)
                | Self::Net(_)
                | Self::NetMove(_)
                | Self::Invite(_)
                | Self::Accept(_)
                | Self::Room(_)
                | Self::Default(_)
                | Self::Afar(_)
        )
    }

    fn width(&self) -> f32 {
        match self {
            Self::Help => 820.0,
            Self::Herdr(dialog) => dialog.width(),
            Self::Net(_)
            | Self::Confirm(_)
            | Self::OnPhone(_)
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

fn draw(app: &mut App, ctx: &egui::Context) {
    let Some(mut overlay) = app.overlay.take() else {
        return;
    };
    if let Overlay::Viewer(mut file) = overlay {
        if !viewer::show(app, ctx, &mut file) {
            app.overlay = Some(Overlay::Viewer(file));
        } else if file.is_part_of_message() {
            app.back_to_message();
        }
        return;
    }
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
        Overlay::Invite(sheet) if close => sheet.close(app),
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
    Modal::new(id)
        .area(area)
        .backdrop_color(shade(ctx))
        .frame(Frame::NONE)
        .show(ctx, |ui| {
            let p = Palette::of(ui);
            let mut round = CornerRadius::same(theme::DIALOG);
            if is_narrow {
                (round.sw, round.se) = (0, 0);
            }
            Frame::new()
                .fill(p.card)
                .stroke(edge(ui))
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

/// What is over the window while a dialog is open.
pub(crate) fn shade(ctx: &egui::Context) -> Color32 {
    match ctx.global_style().visuals.dark_mode {
        true => Color32::from_black_alpha(153),
        false => Color32::from_rgba_unmultiplied(0x14, 0x17, 0x1e, 82),
    }
}

/// A line around a dialog, where it would not be seen without one.
pub(crate) fn edge(ui: &Ui) -> Stroke {
    match crate::herdr::look::is_on(ui) {
        true => Stroke::new(1.0, crate::herdr::look::edge(ui)),
        false => Stroke::NONE,
    }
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
        Overlay::Elsewhere => elsewhere::show(app, ui),
        Overlay::Task(sheet) => sheet.show(app, ui),
        Overlay::NewAgent(sheet) => sheet.show(app, ui),
        Overlay::Plane(sheet) => sheet.show(app, ui),
        Overlay::Rename(rename) => rename.show(app, ui),
        Overlay::Room(edit) => edit.show(app, ui),
        Overlay::Members(members) => members.show(app, ui),
        Overlay::Move(sheet) => sheet.show(app, ui),
        Overlay::Give(sheet) => sheet.show(app, ui),
        Overlay::Wish(sheet) => sheet.show(app, ui),
        Overlay::Around(sheet) => sheet.show(app, ui),
        Overlay::GuestEdit(edit) => edit.show(app, ui),
        Overlay::Default(edit) => edit.show(app, ui),
        Overlay::Change(sheet) => sheet.show(app, ui),
        Overlay::AskFirst(ask) => ask.show(app, ui),
        Overlay::Afar(sheet) => sheet.show(app, ui),
        Overlay::Folders(sheet) => sheet.show(app, ui),
        Overlay::Tune(sheet) => sheet.show(app, ui),
        Overlay::Limits(edit) => edit.show(app, ui),
        Overlay::Bounds(sheet) => sheet.show(app, ui),
        Overlay::Timed(sheet) => sheet.show(app, ui),
        Overlay::Net(edit) => edit.show(app, ui),
        Overlay::NetMove(sheet) => sheet.show(app, ui),
        Overlay::OnPhone(sheet) => sheet.show(app, ui),
        Overlay::ShareText(sheet) => sheet.show(app, ui),
        Overlay::Permit(sheet) => sheet.show(app, ui),
        // It has a frame of its own.
        Overlay::Viewer(_) => Next::Stay,
        Overlay::Pin(pin) => pin.show(app, ui),
        Overlay::LogIn(login) => login.show(app, ui),
        Overlay::Own(sheet) => sheet.show(app, ui),
        Overlay::Backup(sheet) => sheet.show(app, ui),
        Overlay::Problem(problem) => problem.show(app, ui),
        Overlay::Confirm(confirm) => confirm.show(app, ui),
        Overlay::Dismiss(dismiss) => dismiss.show(app, ui),
        Overlay::Invite(invite) => invite.show(app, ui),
        Overlay::Accept(accept) => accept.show(app, ui),
        Overlay::Name(name) => name.show(app, ui),
        Overlay::Template(file) => file.show(app, ui),
        Overlay::Herdr(dialog) => dialog.show(app, ui),
        Overlay::Device(device) => serving::device(app, ui, *device),
    }
}
