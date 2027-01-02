//! Terminals of a machine: as a window here or on another machine, and what has to be
//! allowed for them. One in the page needs no window, so it is only there.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{Area, MachineInfo, Request, SshAsk, SshInfo};

use super::{afar::forbid, title};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Select},
    overlays::{
        Overlay,
        afar::{AfarEdit, What},
        failure_lines, permit,
    },
    text,
    theme::{self, Tone},
    views::joining::command_line,
};

/// What the Human does where the server is missing. murmur never turns one on.
type Steps = &'static [(&'static str, &'static str)];
const MACOS: Steps = &[
    ("On that Mac, open System Settings, General, Sharing.", ""),
    ("Turn on Remote Login.", ""),
];
const WINDOWS: Steps = &[
    ("On that machine, open PowerShell as administrator.", ""),
    (
        "Install the server:",
        "Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0",
    ),
    ("Start it:", "Start-Service sshd"),
    (
        "Start it with the machine:",
        "Set-Service sshd -StartupType Automatic",
    ),
];
const LINUX: Steps = &[
    (
        "On that machine, install the package openssh-server. Arch calls it openssh.",
        "",
    ),
    ("Turn it on:", "sudo systemctl enable --now sshd"),
    ("On Debian and Ubuntu:", "sudo systemctl enable --now ssh"),
];

pub(super) fn show(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let blocked = app.model.blocked();
    let known = app.gauges(machine.id).map(|known| &known.ssh);
    if let Some(failure) = known.and_then(|known| known.failure.clone()) {
        failure_lines(ui, &failure);
        if ui.add(Button::new("Try again").blocked(blocked)).clicked() {
            app.look_ssh(machine.id);
        }
        return;
    }
    let is_busy = known.is_some_and(|known| known.is_busy);
    let Some(info) = known.and_then(|known| known.info.clone()) else {
        // As high as the question whether they are allowed.
        let height = 54.0 + 2.0 * ui.spacing().item_spacing.y + theme::control(ui);
        kit::held(ui, height, |ui| {
            kit::note(ui, "Asking the machine");
        });
        return;
    };
    if !info.allowed || info.is_paused {
        return not_allowed(app, ui, machine, &info);
    }
    let user = text::one_line(&info.user, 60);
    let about = format!("As {user}. Each new terminal needs your PIN.");
    let mark = (icons::CHECK_CIRCLE, "Allowed", Tone::Good);
    state(ui, "Terminals", mark, &about);
    open(app, ui, machine, &info);
    server(app, ui, machine, &info, is_busy);
    let stop = Button::new("Forbid terminals").danger();
    if ui.add(stop.blocked(blocked)).clicked() {
        app.overlay = Some(forbid(machine, Area::Ssh, "Open a terminal"));
    }
}

fn not_allowed(app: &mut App, ui: &mut Ui, machine: &MachineInfo, info: &SshInfo) {
    let (word, about, yes) = match info.is_paused {
        true => (
            "Paused",
            "The PIN of the room changed. Allow it again to go on.".to_owned(),
            "Allow again",
        ),
        false => (
            "Not allowed yet",
            format!(
                "Nobody can open a terminal on {} through murmur. You allow it once.",
                machine.name
            ),
            "Allow",
        ),
    };
    state(ui, "Terminals", (icons::LOCK, word, Tone::Warn), &about);
    let guest = app.model.guest();
    let blocked = app.model.blocked();
    let blocked = blocked.or(guest.as_ref().map(|_| "Only possible in a room of yours"));
    if ui
        .add(Button::new(yes).named("Allow terminals").blocked(blocked))
        .clicked()
    {
        permit::open(app, &machine.name, Area::Ssh);
    }
}

/// A window here, or on another machine of the Human.
fn open(app: &mut App, ui: &mut Ui, machine: &MachineInfo, info: &SshInfo) {
    let blocked = app.model.blocked();
    let is_ready = info.server.is_some() && info.problem.is_none();
    let why = (!is_ready).then_some("The SSH server there has to run first");
    let blocked = blocked.or(why);
    let status = app.model.status.clone();
    let others: Vec<_> = status
        .iter()
        .flat_map(|status| &status.machines)
        .filter(|one| one.id != machine.id && !one.is_foreign && one.online && !one.is_this)
        .map(|one| one.name.clone())
        .collect();
    let mut on = None;
    let row = |ui: &mut Ui| {
        if !machine.is_this {
            let open = Button::new("Open a terminal").icon(icons::KEYBOARD);
            if ui.add(open.blocked(blocked)).clicked() {
                on = Some(None);
            }
        }
        if !others.is_empty() {
            let names = others.iter().map(|name| (name.to_string(), String::new()));
            let names: Vec<_> = names.collect();
            let select = Select {
                id: "terminal on",
                name: "Open a terminal window on",
                word: "Open a window on",
                blocked,
            };
            if let Some(index) = select.show(ui, &names, None) {
                on = Some(Some(others[index].clone()));
            }
        }
    };
    if machine.is_this {
        kit::note(
            ui,
            "You sit at this machine. A terminal here can open on your other machines, and in \
             the page on your phone.",
        );
    }
    if !machine.is_this || !others.is_empty() {
        kit::controls(ui, row);
    }
    if let Some(on) = on {
        let there = on.clone().or_else(|| this(app));
        let Some(there) = there else {
            return;
        };
        let ask = SshAsk::Window {
            machine: machine.name.clone(),
            on,
        };
        app.act(Action::SshWindow(there), Request::Ssh(ask));
    }
}

fn this(app: &App) -> Option<murmur_core::Label> {
    let status = app.model.status.as_ref()?;
    let this = status.machines.iter().find(|one| one.is_this)?;
    Some(this.name.clone())
}

fn server(app: &mut App, ui: &mut Ui, machine: &MachineInfo, info: &SshInfo, is_busy: bool) {
    let is_there = info.server.is_some();
    if is_there && info.problem.is_none() {
        let about = format!(
            "Port {}. It is for windows, and the command murmur ssh {}.",
            info.port, machine.name
        );
        let mark = (icons::CHECK_CIRCLE, "Ready", Tone::Good);
        state(ui, "SSH server", mark, &about);
        if ui.add(port_button(app)).clicked() {
            change_port(app, machine, info.port);
        }
        return;
    }
    let word = if is_there {
        "Not ready"
    } else {
        "No SSH server"
    };
    let about = "A terminal window needs it. A terminal in the page works without.";
    let mark = (icons::WARNING, word, Tone::Warn);
    state(ui, "SSH server", mark, about);
    match &info.problem {
        Some(problem) if is_there => failure_lines(ui, problem),
        _ => {
            let steps = match info.system.as_str() {
                "macos" => MACOS,
                "windows" => WINDOWS,
                _ => LINUX,
            };
            for (index, (words, command)) in steps.iter().enumerate() {
                kit::note(ui, format!("{}. {words}", index + 1));
                if !command.is_empty() && command_line(ui, command) {
                    ui.ctx().copy_text((*command).to_owned());
                    app.notices.done("Copied".into(), None);
                }
            }
        }
    }
    let busy = is_busy.then_some("It is being checked");
    let check = Button::new("Check again").icon(icons::ARROWS_CLOCKWISE);
    let check = check.blocked(app.model.blocked().or(busy));
    let port = port_button(app);
    kit::controls(ui, |ui| {
        if ui.add(check).clicked() {
            app.look_ssh(machine.id);
        }
        if ui.add(port).clicked() {
            change_port(app, machine, info.port);
        }
    });
}

fn port_button(app: &App) -> Button<'static> {
    let guest = app
        .model
        .guest()
        .map(|_| "Only possible in a room of yours");
    Button::new("Change port").blocked(app.model.blocked().or(guest))
}

fn change_port(app: &mut App, machine: &MachineInfo, old: u16) {
    let edit = AfarEdit::new(machine.name.clone(), machine.is_this, What::Port(old));
    app.overlay = Some(Overlay::Afar(Box::new(edit)));
}

fn state(ui: &mut Ui, name: &str, (glyph, word, tone): (&str, &str, Tone), about: &str) {
    ui.add_space(4.0);
    kit::line(ui, 22.0, |ui| {
        kit::right(ui, |ui| {
            kit::badge(ui, glyph, word, tone);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| title(ui, name));
        });
    });
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.add(
        eframe::egui::Label::new(
            eframe::egui::RichText::new(about)
                .font(theme::regular(theme::SMALL))
                .color(theme::Palette::of(ui).soft),
        )
        .wrap(),
    );
}
