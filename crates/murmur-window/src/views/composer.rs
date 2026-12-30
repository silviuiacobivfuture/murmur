//! Writes a message to an agent or group, always as the Human.

use eframe::egui::{
    self, Frame, Id, Key, KeyboardShortcut, Margin, Modifiers, RichText, Role, TextEdit, Ui,
    WidgetInfo,
};
use murmur_core::{Policy, Recipient};
use murmur_proto::{Request, Sender};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, icon_button},
    overlays::{Overlay, files::FilePicker},
    text,
    theme::{self, Palette, Tone},
    views::talk::Draft,
};

const ROWS: usize = 2;
const TALLEST: f32 = 180.0;

pub fn show(app: &mut App, ui: &mut Ui, with: &Recipient) {
    let id = Id::unique("composer");
    let mut draft = app.talk.drafts.remove(with).unwrap_or_default();
    let focused = ui.memory(|memory| memory.has_focus(id));
    let open = app.overlay.is_none();
    // `consume_key` alone would also take Shift+Enter.
    let mut send = focused
        && open
        && ui.input_mut(|i| i.modifiers.is_none() && i.consume_key(Modifiers::NONE, Key::Enter));

    let p = Palette::of(ui);
    let hint = format!("Write to {}", app.model.words_of(with));
    let resting = is_resting(ui, &draft, focused || app.talk.focus);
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
    entry.fill(p.card).inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        if resting {
            let height = theme::control(ui);
            kit::line(ui, height, |ui| {
                kit::right(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    send |= send_button(app, ui, with, &draft);
                    attach(app, ui, with, draft.sending);
                    let across = egui::Layout::left_to_right(egui::Align::Center);
                    ui.with_layout(across, |ui| {
                        write(app, ui, (id, &hint, 1), &mut draft);
                    });
                });
            });
            return;
        }
        replying(ui, &mut draft);
        egui::ScrollArea::vertical()
            .max_height(TALLEST)
            .show(ui, |ui| write(app, ui, (id, &hint, ROWS), &mut draft));
        files(ui, &mut draft.files);
        // On a small window it needs a line of its own.
        let apart = theme::is_small(ui);
        if apart {
            permission(ui, &mut draft.ask_each);
        }
        kit::small_controls(ui, |ui| {
            attach(app, ui, with, draft.sending);
            if !apart {
                permission(ui, &mut draft.ask_each);
            }
            kit::right(ui, |ui| {
                send |= send_button(app, ui, with, &draft);
                let (line, tone) = explain(app, with);
                kit::text(ui, line, theme::regular(theme::SMALL), Some(tone));
            });
        });
    });

    deliver(app, with, draft, send);
}

/// On a small window an empty field nobody writes in is one line. Leaving it
/// for a button beside it does not end that at once, since the button would move
/// away under the pointer.
fn is_resting(ui: &Ui, draft: &Draft, focused: bool) -> bool {
    const LEAVES: f64 = 0.25;
    if !theme::is_narrow(ui.ctx()) || !draft.is_empty() || draft.reply.is_some() {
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

fn write(app: &mut App, ui: &mut Ui, (id, hint, rows): (Id, &str, usize), draft: &mut Draft) {
    let newline = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);
    let edit = TextEdit::multiline(&mut draft.text)
        .id(id)
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .hint_text(RichText::new(hint).color(Palette::of(ui).faint))
        .font(theme::regular(theme::written(ui)))
        .desired_width(f32::INFINITY)
        .desired_rows(rows)
        .return_key(newline)
        .interactive(!draft.sending);
    let response = ui.add(edit);
    response.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, true, hint));
    if app.talk.focus && app.overlay.is_none() {
        app.talk.focus = false;
        response.request_focus();
    }
}

fn attach(app: &mut App, ui: &mut Ui, with: &Recipient, sending: bool) {
    let attach = Button::new("Attach files").icon(icons::PAPERCLIP);
    let attach = attach
        .bare()
        .small()
        .icon_only()
        .tip("Attach files (Ctrl+O)");
    let blocked = sending.then_some("It is being sent");
    if ui.add(attach.blocked(blocked)).clicked() {
        app.overlay = Some(Overlay::Files(FilePicker::attach(with.clone(), ui.ctx())));
    }
}

fn send_button(app: &App, ui: &mut Ui, with: &Recipient, draft: &Draft) -> bool {
    let blocked = cannot_send(app, with, draft);
    let label = if draft.sending { "Sending" } else { "Send" };
    let button = Button::new(label).icon(icons::PAPER_PLANE_RIGHT).primary();
    ui.add(button.small().tip("Enter").blocked(blocked))
        .clicked()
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

/// Sends a message if it can be sent, and keeps what is written until it was.
pub fn deliver(app: &mut App, with: &Recipient, mut draft: Draft, send: bool) {
    let ready =
        !draft.is_empty() && !draft.sending && app.model.is_online() && nobody(app, with).is_none();
    if send && ready {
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
    if !draft.is_empty() || draft.reply.is_some() || draft.ask_each {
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
    kit::check(ui, &mut together, label).on_hover_text(tip);
    *ask_each = !together;
}

pub fn files(ui: &mut Ui, files: &mut Vec<std::path::PathBuf>) {
    if files.is_empty() {
        return;
    }
    let mut removed = None;
    ui.horizontal_wrapped(|ui| {
        for (index, file) in files.iter().enumerate() {
            let name = file
                .file_name()
                .unwrap_or(file.as_os_str())
                .to_string_lossy();
            let name = text::one_line(&name, 40);
            ui.push_id(index, |ui| {
                let label = format!("{name}  ×");
                let chip = Button::new(&label).icon(icons::PAPERCLIP).small();
                let tip = format!("Remove {}", text::one_line(&file.to_string_lossy(), 200));
                if ui.add(chip.tip(&tip)).clicked() {
                    removed = Some(index);
                }
            });
        }
    });
    if let Some(index) = removed {
        files.remove(index);
    }
}

pub fn cannot_send(app: &App, with: &Recipient, draft: &Draft) -> Option<&'static str> {
    if draft.sending {
        Some("It is being sent")
    } else if let Some(reason) = nobody(app, with) {
        Some(reason)
    } else if draft.is_empty() {
        Some("Write something or attach a file first")
    } else {
        app.model.blocked()
    }
}

/// Why a message would reach nobody.
pub fn nobody(app: &App, with: &Recipient) -> Option<&'static str> {
    match with {
        Recipient::Agent(_) => {
            let is_removed = app.model.is_removed(with);
            is_removed.then_some("This agent is not in the room any more")
        }
        Recipient::Group(name) => {
            let is_empty = app.model.status.is_some() && app.model.count_in(name) == 0;
            is_empty.then_some("No agent is in this group now")
        }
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
