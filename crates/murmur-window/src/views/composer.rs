//! Writes a message to an agent or group, always as the Human.

use eframe::egui::{
    self, Frame, Id, Key, KeyboardShortcut, Margin, Modifiers, RichText, Role, TextEdit, Ui,
    WidgetInfo,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
};
use murmur_core::{Policy, Recipient};
use murmur_proto::{Request, Sender};

pub use super::given_cards::files;
use super::{composer_closed, composer_phone, names_offered, pasted};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, icon_button},
    overlays::{Overlay, files::FilePicker},
    theme::{self, Palette, Tone},
    views::talk::Draft,
};

const ROWS: usize = 2;
pub(super) const TALLEST: f32 = 180.0;

pub fn show(app: &mut App, ui: &mut Ui, with: &Recipient) {
    if let Some(closed) = app.closed_chat(with) {
        return composer_closed::show(app, ui, with, &closed);
    }
    let id = Id::unique("composer");
    let mut draft = app.talk.drafts.remove(with).unwrap_or_default();
    let focused = ui.memory(|memory| memory.has_focus(id));
    let open = app.overlay.is_none();
    // The names take their keys first.
    let mut cursor = match focused && open {
        true => names_offered::keys(ui, &mut app.talk.names, &mut draft.text),
        false => None,
    };
    if focused
        && draft.edit.is_some()
        && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
    {
        app.talk.drafts.insert(with.clone(), draft);
        app.talk.stop_edit(with);
        draft = app.talk.drafts.remove(with).unwrap_or_default();
    }
    if focused && open {
        pasted::take(app, ui, &mut draft);
    }
    let mut send = focused
        && open
        && ui.input_mut(|i| i.modifiers.is_none() && i.consume_key(Modifiers::NONE, Key::Enter));

    let p = Palette::of(ui);
    let hint = format!("Write to {}", app.model.words_of(with));
    let place = Id::unique("composer place");
    // What is above the text is gone as soon as the keys are nowhere in it.
    let is_inside = ui.memory(|memory| memory.focused()).is_some_and(|focus| {
        let (last, now): (Option<egui::Rect>, _) = (
            ui.data(|data| data.get_temp(place)),
            ui.ctx().read_response(focus),
        );
        let both = last.zip(now);
        both.is_some_and(|(last, now)| {
            // A message that is hidden behind the field is not in it.
            let seen = now.interact_rect;
            seen.is_positive() && last.contains_rect(seen) && now.layer_id == ui.layer_id()
        })
    });
    let resting = is_resting(ui, &draft, focused || is_inside || app.talk.focus);
    if theme::is_small(ui) {
        let field = composer_phone::Field {
            id,
            hint: &hint,
            focused,
            resting,
            cursor,
        };
        let drawn = ui.scope(|ui| composer_phone::show(app, ui, with, &mut draft, field));
        let (done, inside) = (drawn.inner, drawn.response.rect.expand(9.0));
        ui.data_mut(|data| data.insert_temp(place, inside));
        deliver(app, with, draft, send | done.send);
        if done.stops_edit {
            app.talk.stop_edit(with);
        }
        return;
    }
    let margin = match resting {
        true => Margin {
            left: 14,
            right: 2,
            ..Margin::ZERO
        },
        false => Margin {
            left: 14,
            right: 10,
            top: 10,
            bottom: 8,
        },
    };
    let entry = kit::entry(ui, focused).corner_radius(theme::ROUND);
    // The ring is outside of what the panel shows.
    ui.set_clip_rect(ui.clip_rect().expand(2.0));
    let mut stops_edit = false;
    let drawn = entry.fill(p.card).inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        if resting {
            let height = theme::control(ui);
            kit::line(ui, height, |ui| {
                kit::right(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    attach(app, ui, with, &draft);
                    let across = egui::Layout::left_to_right(egui::Align::Center);
                    ui.with_layout(across, |ui| {
                        write(app, ui, (id, &hint, 1), &mut draft);
                    });
                });
            });
            return;
        }
        replying(ui, &mut draft);
        if editing(ui, &draft) {
            stops_edit = true;
        }
        cursor = names_offered::show(ui, &mut app.talk.names, &mut draft.text).or(cursor);
        if let Some(cursor) = cursor {
            place_cursor(ui, id, cursor);
        }
        egui::ScrollArea::vertical()
            .max_height(TALLEST)
            .show(ui, |ui| write(app, ui, (id, &hint, ROWS), &mut draft));
        files(app, ui, &mut draft, with);
        // On a small window it needs a line of its own.
        let apart = theme::is_small(ui);
        if apart && draft.edit.is_none() {
            permission(ui, &mut draft.ask_each);
        }
        kit::small_controls(ui, |ui| {
            attach(app, ui, with, &draft);
            if !apart && draft.edit.is_none() {
                permission(ui, &mut draft.ask_each);
            }
            kit::right(ui, |ui| {
                send |= send_button(app, ui, with, &draft);
                let (line, tone) = explain(app, with);
                kit::text(ui, line, theme::regular(theme::SMALL), Some(tone));
            });
        });
    });
    let inside = drawn.response.rect.expand(9.0);
    ui.data_mut(|data| data.insert_temp(place, inside));

    deliver(app, with, draft, send);
    if stops_edit {
        app.talk.stop_edit(with);
    }
}

/// On a small window an empty field nobody writes in is one line. Leaving it
/// for a button beside it does not end that at once, since the button would move
/// away under the pointer.
fn is_resting(ui: &Ui, draft: &Draft, focused: bool) -> bool {
    const LEAVES: f64 = 0.25;
    let is_begun = !draft.is_unused();
    if !theme::is_narrow(ui.ctx()) || is_begun {
        return false;
    }
    let (now, id) = (ui.input(|input| input.time), Id::unique("written"));
    if focused {
        ui.data_mut(|data| data.insert_temp(id, now));
        return false;
    }
    let last: Option<f64> = ui.data(|data| data.get_temp(id));
    let left = last.map_or(0.0, |last| last + LEAVES - now);
    if left > 0.0 {
        let left = std::time::Duration::from_secs_f64(left);
        ui.ctx().request_repaint_after(left);
    }
    left <= 0.0
}

pub(super) fn write(
    app: &mut App,
    ui: &mut Ui,
    (id, hint, rows): (Id, &str, usize),
    draft: &mut Draft,
) {
    let newline = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);
    let edit = TextEdit::multiline(&mut draft.text)
        .id(id)
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        // The name is above it, and a small window has one line for this.
        .hint_text(
            RichText::new(if theme::is_small(ui) { "Message" } else { hint })
                .color(Palette::of(ui).faint),
        )
        .font(theme::regular(theme::written(ui)))
        .desired_width(f32::INFINITY)
        .desired_rows(rows)
        .return_key(newline)
        .interactive(!draft.sending);
    let shown = edit.show(ui);
    let response = shown.response.response;
    if response.changed() {
        draft.note = None;
        let cursor = shown.cursor_range.map(|range| range.primary.index.0);
        app.talk.names = cursor.and_then(|cursor| names_offered::offer(app, &draft.text, cursor));
    } else if !response.has_focus() && !response.lost_focus() {
        app.talk.names = None;
    }
    response.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, true, hint));
    if app.talk.focus && app.overlay.is_none() {
        app.talk.focus = false;
        response.request_focus();
        if draft.edit.is_some() {
            place_cursor(ui, id, draft.text.chars().count());
        }
    }
}

pub(super) fn attach(app: &mut App, ui: &mut Ui, with: &Recipient, draft: &Draft) {
    let attach = Button::new("Attach files").icon(icons::PAPERCLIP);
    let attach = attach.small().icon_only().tip("Attach files (Ctrl+O)");
    let blocked = match (&draft.edit, draft.sending) {
        (Some(_), _) => Some("Its files stay as they are"),
        (_, true) => Some("It is being sent"),
        _ => None,
    };
    // The same one while the field is a line and while it is open, or it loses the keys.
    let own = egui::UiBuilder::new().scope_id(Id::unique("attach files"));
    let attach = ui.scope_builder(own, |ui| ui.add(attach.blocked(blocked)));
    if attach.inner.clicked() {
        app.overlay = Some(Overlay::Files(FilePicker::attach(with.clone(), ui.ctx())));
    }
}

pub(super) fn send_button(app: &App, ui: &mut Ui, with: &Recipient, draft: &Draft) -> bool {
    let blocked = cannot_send(app, with, draft);
    let label = if draft.sending { "Sending" } else { "Send" };
    let button = Button::new(label).icon(icons::PAPER_PLANE_RIGHT).primary();
    let button = match theme::is_small(ui) {
        true => button.round(),
        // Two columns leave no room for the word.
        false if theme::is_narrow(ui.ctx()) => button.small().icon_only(),
        false => button.small(),
    };
    ui.add(button.tip("Enter").blocked(blocked)).clicked()
}

/// The message that this one answers.
pub fn replying(ui: &mut Ui, draft: &mut Draft) {
    if let Some((_, start)) = draft.reply.clone() {
        kit::controls(ui, |ui| {
            kit::icon(
                ui,
                icons::ARROW_BEND_UP_LEFT,
                theme::ICON_SMALL,
                Tone::Accent,
            );
            kit::right(ui, |ui| {
                if icon_button(ui, icons::X, "Do not reply to this message").clicked() {
                    draft.reply = None;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    kit::faint(ui, format!("Reply to: {start}"));
                });
            });
        });
    }
}

/// The message that gets other words. Returns whether it stays as it is.
pub fn editing(ui: &mut Ui, draft: &Draft) -> bool {
    let Some(edit) = &draft.edit else {
        return false;
    };
    let words = match edit.files {
        0 => "Change your message",
        1 => "Change your message. Its file stays",
        _ => "Change your message. Its files stay",
    };
    kit::controls(ui, |ui| {
        kit::icon(ui, icons::PENCIL_SIMPLE, theme::ICON, Tone::Accent);
        kit::right(ui, |ui| {
            let leave = icon_button(ui, icons::X, "Leave the message as it is").clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                kit::faint(ui, words);
            });
            leave
        })
    })
}

pub(super) fn place_cursor(ui: &Ui, id: Id, cursor: usize) {
    let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    let at = CCursorRange::one(CCursor::new(cursor));
    state.cursor.set_char_range(Some(at));
    state.store(ui.ctx(), id);
    ui.memory_mut(|memory| memory.request_focus(id));
}

/// Sends a message if it can be sent, and keeps what is written until it was.
pub fn deliver(app: &mut App, with: &Recipient, mut draft: Draft, send: bool) {
    let ready =
        draft.edit.is_none() && app.model.is_online() && cannot_send(app, with, &draft).is_none();
    let is_ready_edit = draft.edit.is_some() && cannot_send(app, with, &draft).is_none();
    if send && is_ready_edit {
        app.send_changed(with, &mut draft);
    } else if send && ready {
        let request = Request::Send {
            from: Sender::User,
            to: with.clone(),
            text: draft.text.trim_end().to_owned(),
            files: draft.files.clone(),
            reply_to: draft.reply.as_ref().map(|(id, _)| *id),
            why: String::new(),
            next: String::new(),
            together: !draft.ask_each,
        };
        draft.sending = app.act(Action::Send(with.clone()), request);
        app.talk.focus = true;
    }
    if !draft.is_unused() {
        app.talk.drafts.insert(with.clone(), draft);
    }
}

/// Whether agents may write to each other about this message without asking.
pub fn permission(ui: &mut Ui, ask_each: &mut bool) {
    let mut together = !*ask_each;
    let label = "Let agents work together on this without asking me";
    let tip = "On: agents may message each other about this task at once. It ends with your \
               next message, and policies such as Block still apply.\nOff: you allow each of \
               those messages, as the receiving agent's policy says.";
    kit::tip(kit::check(ui, &mut together, label), tip);
    *ask_each = !together;
}

pub fn cannot_send(app: &App, with: &Recipient, draft: &Draft) -> Option<&'static str> {
    if draft.sending {
        Some("It is being sent")
    } else if let Some(reason) = nobody(app, with) {
        Some(reason)
    } else if let Some(edit) = &draft.edit {
        let is_empty = draft.text.trim().is_empty() && edit.files == 0;
        is_empty
            .then_some("Write something first")
            .or(app.model.blocked())
    } else if draft.is_empty() {
        Some("Write something or attach a file first")
    } else {
        app.given.blocked(&draft.files).or(app.model.blocked())
    }
}

/// Why a message would reach nobody.
pub fn nobody(app: &App, with: &Recipient) -> Option<&'static str> {
    match with {
        Recipient::Agent(_) if !app.model.is_gone(with) => None,
        Recipient::Agent(_) => Some("This agent was removed from this room"),
        Recipient::Group(_) if app.model.status.is_none() => None,
        Recipient::Group(name) if app.model.count_in(name) > 0 => None,
        Recipient::Group(_) => Some("No agent is in this group now"),
    }
}

/// What will happen to the message, before it is sent.
pub fn explain(app: &App, with: &Recipient) -> (String, Tone) {
    if let Some(reason) = nobody(app, with) {
        return (reason.into(), Tone::Warn);
    }
    let address = match with {
        Recipient::Agent(address) => address,
        Recipient::Group(name) => {
            let about = app.model.about_group(name).to_lowercase();
            return (format!("Sent as you to {about}"), Tone::Plain);
        }
    };
    match app.model.agent(address) {
        Some((_, agent)) if agent.policy.policy == Policy::Block => (
            "This agent blocks messages, so it will be rejected".into(),
            Tone::Warn,
        ),
        Some((machine, _)) if !machine.online => (
            format!("{} is offline, so it will wait", machine.name),
            Tone::Warn,
        ),
        Some((_, agent)) if agent.policy.policy == Policy::Inbox => (
            "Sent as you. The agent reads it on its next turn".into(),
            Tone::Plain,
        ),
        _ => (
            "Sent as you. Shift+Enter for a new line".into(),
            Tone::Plain,
        ),
    }
}
