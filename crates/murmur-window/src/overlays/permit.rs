//! The one yes with which the Human's other machines and their phone may work on a machine.
//! It has three parts, and each can be left out. It opens above another dialog, which
//! comes back after the yes and after a cancel.

mod answers;

use eframe::egui::{Key, ScrollArea, Ui};
use murmur_core::Label;
use murmur_proto::{
    Allowed, Area, ControlAsk, ControlReply, Failure, Permits, Reply, Request, Secret,
    StartFolders, permit_terms,
};

pub use self::answers::answered;
use super::{
    Next, Overlay, failure_lines, focus_once,
    pin::{PinPrompt, Then},
};
use crate::{
    action::Action,
    app::App,
    kit::{self, Button, Field, Offer, segmented},
    text,
    theme::{self, Tone},
};

/// What could not be opened, on which machine.
struct Closed {
    machine: Label,
    what: String,
    failure: Failure,
}

pub struct Permit {
    machine: Label,
    /// All machines of the Human, and not only that one.
    on_all: bool,
    parts: Vec<Area>,
    /// New agents may start in every folder, and not only where agents worked before.
    any_folder: bool,
    password: String,
    /// The machine wants it, although it was not expected.
    needs_password: bool,
    /// What is open now, once the machines said it.
    known: Vec<Permits>,
    /// Those that are still to be asked, the present one first.
    left: Vec<Label>,
    closed: Vec<Closed>,
    failure: Option<Failure>,
    focused: bool,
    under: Option<Box<Overlay>>,
}

/// Asks for one yes for `machine`, for a dialog that needs `part`, which is chosen already.
pub fn open(app: &mut App, machine: &Label, part: Area) {
    open_for(app, machine, &[part]);
}

/// The same with several parts chosen.
pub fn open_for(app: &mut App, machine: &Label, parts: &[Area]) {
    let sheet = Permit {
        machine: machine.clone(),
        on_all: false,
        parts: parts.to_vec(),
        any_folder: false,
        password: String::new(),
        needs_password: false,
        known: Vec::new(),
        left: Vec::new(),
        closed: Vec::new(),
        failure: None,
        focused: false,
        under: app.overlay.take().map(Box::new),
    };
    app.act(Action::Permits, Request::Control(ControlAsk::Permits));
    let sheet = Box::new(sheet);
    let has_pin = app.model.status.as_ref().is_none_or(|one| one.pin_set);
    let then = Then::Open(Box::new(Overlay::Permit(sheet)));
    app.overlay = Some(match (has_pin, app.model.is_locked()) {
        (false, _) => Overlay::Pin(PinPrompt::set_then(then)),
        (true, true) => Overlay::Pin(PinPrompt::unlock().and_then(then)),
        (true, false) => match then {
            Then::Open(sheet) => *sheet,
            _ => return,
        },
    });
}

/// The sheet, also while the PIN is asked for above it.
pub fn find(overlay: &mut Option<Overlay>) -> Option<&mut Permit> {
    match overlay.as_mut()? {
        Overlay::Permit(sheet) => Some(sheet),
        Overlay::Pin(prompt) => {
            let then = match &mut prompt.then {
                Some(Then::Open(dialog)) => Some(dialog.as_mut()),
                _ => None,
            };
            match then.or(prompt.under.as_deref_mut())? {
                Overlay::Permit(sheet) => Some(sheet),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A dialog that opened this one while it was drawn goes below it. Any other comes back.
pub fn keep_below(app: &mut App, dialog: Overlay) -> Option<Overlay> {
    match find(&mut app.overlay).filter(|sheet| sheet.under.is_none()) {
        Some(sheet) => {
            sheet.under = Some(Box::new(dialog));
            None
        }
        None => Some(dialog),
    }
}

/// The PIN was not given, so the dialog below comes back.
pub fn cancelled(then: Option<Then>, app: &mut App) {
    if let Some(Then::Open(dialog)) = then
        && let Overlay::Permit(sheet) = *dialog
    {
        sheet.close(app);
    }
}

fn label(part: Area) -> &'static str {
    match part {
        Area::Control => "Change its settings",
        Area::Starts => "Start agents",
        Area::Ssh => "Open a terminal",
    }
}

impl Permit {
    pub fn renamed(&mut self, renames: &crate::names::Renames) {
        if let Some(under) = &mut self.under {
            under.renamed(renames);
        }
    }

    /// Goes back to the dialog below.
    pub fn close(self, app: &mut App) {
        app.overlay = self.under.map(|under| *under);
    }

    pub fn learned(&mut self, known: Vec<Permits>) {
        self.known = known;
    }

    fn is_open(&self, machine: &Label, part: Area) -> bool {
        let there = self.known.iter().find(|one| one.machine == *machine);
        let mut parts = there.into_iter().flat_map(|one| &one.parts);
        parts.any(|one| one.part == part && one.allowed == Allowed::Yes)
    }

    fn is_known(&self, machine: &Label) -> bool {
        Area::ALL.iter().any(|part| self.is_open(machine, *part))
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let own = own_machines(app);
        let title = match self.on_all {
            true => "Allow your machines to work on each other?".to_owned(),
            false => format!("Allow your other machines to work on {}?", self.machine),
        };
        if super::title(ui, &title) {
            return Next::Close;
        }
        let below = 32.0 + theme::control(ui) + 24.0;
        let (asks, entered) = ScrollArea::vertical()
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                self.about(ui, &own)
            })
            .inner;
        let machines = self.machines(&own);
        let is_waiting = !self.left.is_empty();
        if let Some(machine) = self.left.first() {
            kit::note(ui, format!("Asking {machine}"));
        }
        let guest = app.model.guest();
        let is_done = !self.any_folder
            && machines
                .iter()
                .all(|name| self.parts.iter().all(|part| self.is_open(name, *part)));
        let blocked = app.model.blocked();
        let blocked = blocked.or(guest.as_ref().map(|_| "Only possible in a room of yours"));
        let blocked = blocked.or(is_waiting.then_some("Wait a moment"));
        let blocked = blocked.or(self.parts.is_empty().then_some("Choose at least one part"));
        let blocked = blocked.or(is_done.then_some("All of this is allowed already"));
        let missing = asks && self.password.is_empty();
        let blocked = blocked.or(missing.then_some("Enter your murmur password first"));
        ui.add_space(4.0);
        let mut next = Next::Stay;
        let mut yes = false;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let allow = Button::new("Allow").primary().blocked(blocked);
                yes = ui.add(allow).clicked();
                let cancel = ui.add(Button::new("Cancel"));
                if !self.needs_password {
                    focus_once(&mut self.focused, &cancel);
                }
                if cancel.clicked() {
                    next = Next::Close;
                }
            });
        });
        if (yes || entered) && blocked.is_none() {
            self.left = machines;
            self.closed.clear();
            self.failure = None;
            self.send(app);
        }
        next
    }

    /// Returns whether the password is needed, and whether Enter was pressed in it.
    fn about(&mut self, ui: &mut Ui, own: &[(Label, bool)]) -> (bool, bool) {
        if own.len() > 1 {
            let only = format!("Only {}", text::one_line(self.machine.as_str(), 24));
            let options = [(false, only.as_str()), (true, "All of your machines")];
            if let Some(on_all) = segmented(ui, &options, Some(self.on_all)) {
                (self.on_all, self.failure) = (on_all, None);
            }
        }
        self.show_parts(ui);
        let machines = self.machines(own);
        let asks = self.needs_password
            || own
                .iter()
                .any(|(name, is_this)| !is_this && machines.contains(name) && !self.is_known(name));
        let mut entered = false;
        if asks {
            let field = Field::new(("pin", "password"), "Murmur password").secret();
            let field = field.show(ui, &mut self.password);
            if self.needs_password {
                focus_once(&mut self.focused, &field);
            }
            entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            kit::note(ui, "Another machine wants it, because only you know it.");
        }
        for one in &self.closed {
            let words = format!("{} is not open on {}", one.what, one.machine);
            kit::text(ui, words, theme::medium(theme::BODY), Some(Tone::Warn));
            failure_lines(ui, &one.failure);
        }
        if let Some(failure) = &self.failure {
            failure_lines(ui, failure);
        }
        let care = "Each use needs the PIN. Whoever knows the PIN and has one of your machines can \
                    do all of this too.";
        kit::note(ui, care);
        (asks, entered)
    }

    fn show_parts(&mut self, ui: &mut Ui) {
        let name = match self.on_all {
            true => "each of them".to_owned(),
            false => self.machine.to_string(),
        };
        let folders = StartFolders {
            any: self.any_folder,
            list: Vec::new(),
        };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for part in Area::ALL {
                let mut about = permit_terms(&name, part, &folders).join(" ");
                if !self.on_all && self.is_open(&self.machine, part) {
                    about = format!("Allowed already. {about}");
                }
                let offer = Offer {
                    several: true,
                    chosen: self.parts.contains(&part),
                    enabled: self.left.is_empty(),
                    label: label(part),
                    about: &about,
                    key: None,
                };
                if offer.show(ui).clicked() {
                    match self.parts.contains(&part) {
                        true => self.parts.retain(|one| *one != part),
                        false => self.parts.push(part),
                    }
                }
            }
        });
        if self.parts.contains(&Area::Starts) {
            let words = "Where new agents can start";
            kit::text(ui, words, theme::medium(theme::BODY), None);
            let options = [
                (false, "Where they worked before"),
                (true, "In every folder"),
            ];
            if let Some(any) = segmented(ui, &options, Some(self.any_folder)) {
                self.any_folder = any;
            }
        } else {
            self.any_folder = false;
        }
    }

    fn machines(&self, own: &[(Label, bool)]) -> Vec<Label> {
        match self.on_all {
            true => own.iter().map(|(name, _)| name.clone()).collect(),
            false => vec![self.machine.clone()],
        }
    }

    fn send(&self, app: &mut App) {
        let Some(machine) = self.left.first() else {
            return;
        };
        let password = Some(self.password.clone()).filter(|password| !password.is_empty());
        let ask = ControlAsk::Permit {
            machine: machine.clone(),
            allowed: true,
            parts: self.parts.clone(),
            folders: self.any_folder.then(|| StartFolders {
                any: true,
                list: Vec::new(),
            }),
            password: password.map(Secret),
        };
        let action = Action::Permit {
            machine: machine.clone(),
            allowed: true,
        };
        app.act(action, Request::Control(ask));
    }
}

/// The names of the Human's machines, and whether it is this one.
fn own_machines(app: &App) -> Vec<(Label, bool)> {
    let machines = app.model.status.iter().flat_map(|one| &one.machines);
    let own = machines.filter(|one| !one.is_foreign);
    own.map(|one| (one.name.clone(), one.is_this)).collect()
}

impl App {
    /// What is allowed already, for the sheet that is open.
    pub(crate) fn learn_permits(&mut self, reply: Reply) {
        if let Reply::Control(ControlReply::Permits { machines }) = reply
            && let Some(sheet) = find(&mut self.overlay)
        {
            sheet.learned(machines);
        }
    }

    /// Returns whether that was the last machine.
    pub(crate) fn permitted(&mut self, machine: &Label, reply: &Reply) -> bool {
        let is_last = answered(self, machine, Ok(reply));
        self.permits_changed(machine);
        if is_last && let Some(Overlay::Move(sheet)) = &mut self.overlay {
            sheet.allowed = true;
        }
        is_last
    }
}
