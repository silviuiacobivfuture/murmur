//! What the Claude Code of an agent has beside its conversation: its MCP servers and its
//! `CLAUDE.md` files. The machine of the agent reads and changes them. The page has the same
//! in `parts/sheet.js`.

mod form;
mod memory;
mod question;
pub(super) mod row;
mod servers;

use eframe::egui::{Id, ScrollArea, Ui};
use murmur_proto::{
    ClaudeChange, ClaudeParts, ClaudeScope, ClaudeScreen, DriveAsk, DriveReply, Failure, Request,
    Secret,
};

use self::{
    form::{Chosen, Form},
    memory::Writing,
    question::Question,
};
use super::{Next, Overlay, pin::PinPrompt};
use crate::{
    app::App,
    driving::{Doing, Parting, Seat},
    icons,
    kit::{self, Button},
    text::one_line,
    theme::Tone,
    views::fleet,
};

pub(super) const WAITS: &str = "murmur waits for the machine of the agent";

pub struct ClaudeSheet {
    seat: Seat,
    /// `Servers` or `Memory`.
    screen: ClaudeScreen,
    found: Option<ClaudeParts>,
    failure: Option<Failure>,
    /// The number of what was asked, until its answer is there.
    asked: Option<u64>,
    /// What was asked to change.
    wanted: Option<ClaudeChange>,
    question: Option<Question>,
    form: Option<Box<Form>>,
    /// The file that is open.
    writing: Option<Box<Writing>>,
    /// Whose login command is shown.
    pub(super) login: Option<String>,
    pub(super) unfolded: Option<(ClaudeScope, String)>,
    done: String,
    restarts: bool,
    /// The list is not read, or is old.
    is_stale: bool,
}

/// The fields whose earlier texts must be forgotten.
pub fn secrets() -> impl Iterator<Item = Id> {
    let password = Id::unique(("field", Id::unique(("checked", "server-password"))));
    form::secrets().chain([password])
}

pub fn open(app: &mut App, seat: Seat, screen: ClaudeScreen) {
    let is_locked = app.seat_is_locked(&seat);
    let sheet = Overlay::Claude(Box::new(ClaudeSheet::new(seat, screen)));
    app.overlay = Some(match is_locked {
        true => Overlay::Pin(PinPrompt::before(sheet)),
        false => sheet,
    });
}

impl ClaudeSheet {
    fn new(seat: Seat, screen: ClaudeScreen) -> Self {
        Self {
            seat,
            screen,
            found: None,
            failure: None,
            asked: None,
            wanted: None,
            question: None,
            form: None,
            writing: None,
            login: None,
            unfolded: None,
            done: String::new(),
            restarts: false,
            is_stale: true,
        }
    }

    /// An answer for an earlier sheet is not for this one.
    pub fn asked_for(&self, number: u64) -> bool {
        self.asked == Some(number)
    }

    pub fn refused(&mut self, failure: Failure) {
        (self.asked, self.failure) = (None, Some(failure));
    }

    pub fn answered(&mut self, reply: DriveReply) {
        self.asked = None;
        match reply {
            DriveReply::Parts(found) => self.found = Some(*found),
            DriveReply::Server {
                name,
                scope,
                server,
            } => {
                if let Some(form) = &mut self.form {
                    form.fill(name, scope, &server);
                }
            }
            DriveReply::Memory { text, mark, path } => {
                if let Some(writing) = &mut self.writing {
                    writing.fill(text, mark, path);
                }
            }
            DriveReply::Asks { lines, password } => {
                if let Some(change) = self.wanted.take() {
                    self.question = Some(Question {
                        change,
                        lines,
                        is_secret: password,
                        password: String::new(),
                    });
                }
            }
            DriveReply::Changed { text, restart } => {
                self.restarts |= restart;
                self.changed(text);
            }
            DriveReply::Began { .. } => self.changed(began(&self.seat)),
            _ => {}
        }
    }

    fn changed(&mut self, text: String) {
        (self.question, self.form, self.writing) = (None, None, None);
        (self.done, self.is_stale) = (text, true);
    }

    fn send(&mut self, app: &mut App, what: Parting, ask: DriveAsk) {
        self.failure = None;
        let number = app.driving.number();
        let doing = Doing::Parts {
            seat: self.seat.clone(),
            number,
            what,
        };
        self.asked = app.act(doing.into(), Request::Drive(ask)).then_some(number);
    }

    fn change(&mut self, app: &mut App, change: ClaudeChange, sure: bool, password: &str) {
        self.wanted = Some(change.clone());
        let ask = DriveAsk::Change {
            agent: self.seat.who.clone(),
            change: Box::new(change),
            sure,
            password: (!password.is_empty()).then(|| Secret(password.to_owned())),
        };
        self.send(app, Parting::Change { sure }, ask);
    }

    fn title(&self) -> String {
        match (&self.question, &self.form, &self.writing) {
            (Some(question), ..) => question.title(),
            (None, Some(form), _) => form.title(),
            (None, None, Some(writing)) => writing.title(),
            _ => format!("{}: {}", self.screen.title(), self.seat.who),
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, &self.title()) {
            return Next::Close;
        }
        if app.seat_is_locked(&self.seat) {
            open(app, self.seat.clone(), self.screen);
            return Next::Close;
        }
        let off = app.seat_is_off(&self.seat);
        if self.is_stale && self.asked.is_none() && off.is_none() && app.model.is_online() {
            self.is_stale = false;
            let agent = self.seat.who.clone();
            self.send(app, Parting::Look, DriveAsk::Parts { agent });
        }
        let blocked = app.model.blocked().map(str::to_owned).or(off.clone());
        let blocked = blocked.or_else(|| self.asked.is_some().then(|| WAITS.to_owned()));
        let mut next = Next::Stay;
        ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                if let Some(off) = &off {
                    kit::sign(ui, icons::WIFI_SLASH, &format!("{off}."), Tone::Warn);
                }
                if let Some(failure) = &self.failure {
                    super::failure_lines(ui, failure);
                }
                next = self.contents(app, ui, blocked.as_deref());
            });
        next
    }

    fn contents(&mut self, app: &mut App, ui: &mut Ui, blocked: Option<&str>) -> Next {
        if let Some(mut question) = self.question.take() {
            match question.show(ui, blocked) {
                Some(true) => {
                    let (change, password) = (question.change.clone(), question.password.clone());
                    self.change(app, change, true, &password);
                    question.password.clear();
                    self.question = Some(question);
                }
                Some(false) => self.failure = None,
                None => self.question = Some(question),
            }
            return Next::Stay;
        }
        if let Some(mut form) = self.form.take() {
            match form.show(ui, blocked) {
                Some(Chosen::Back) => {
                    self.failure = None;
                    return Next::Stay;
                }
                Some(Chosen::Read(text)) => {
                    let text = Secret(text);
                    self.send(app, Parting::Read, DriveAsk::ReadServer { text });
                }
                Some(Chosen::Save(change)) => self.change(app, change, false, ""),
                None => {}
            }
            self.form = Some(form);
            return Next::Stay;
        }
        if self.writing.is_some() {
            self.write(app, ui, blocked);
            return Next::Stay;
        }
        self.list(app, ui, blocked)
    }

    fn list(&mut self, app: &mut App, ui: &mut Ui, blocked: Option<&str>) -> Next {
        if self.failure.is_some() && ui.add(Button::new("Try again").small()).clicked() {
            (self.is_stale, self.failure) = (true, None);
        }
        if !self.done.is_empty() {
            kit::sign(ui, icons::CHECK_CIRCLE, &self.done, Tone::Good);
        }
        let Some(found) = self.found.clone() else {
            if self.asked.is_some() {
                kit::loading(ui, "Asking its machine");
            }
            return Next::Stay;
        };
        if self.restarts && self.restart(app, ui) {
            return Next::Close;
        }
        if !found.unread.is_empty() {
            let files: Vec<_> = found
                .unread
                .iter()
                .map(|file| one_line(file, 200))
                .collect();
            let files = files.join(", ");
            let words = format!("murmur cannot read {files}. What is in it is missing here.");
            kit::sign(ui, icons::WARNING, &words, Tone::Warn);
        }
        match self.screen {
            ClaudeScreen::Memory => self.files(ui, &found, blocked),
            _ => self.servers(app, ui, &found, blocked),
        }
        if ui.add(again(blocked)).clicked() {
            self.is_stale = true;
        }
        Next::Stay
    }

    /// Returns whether the question about the restart opened.
    fn restart(&self, app: &mut App, ui: &mut Ui) -> bool {
        kit::note(ui, murmur_proto::NEXT_START);
        let found = app.model.agent(&self.seat.who);
        if !found.is_some_and(|(machine, agent)| fleet::can_restart(machine, agent)) {
            return false;
        }
        let button = Button::new("Restart agent").icon(icons::ARROWS_CLOCKWISE);
        let pressed = ui
            .add(button.small().blocked(app.model.blocked()))
            .clicked();
        if pressed {
            app.overlay = Some(Overlay::Confirm(fleet::restart(&self.seat.who)));
        }
        pressed
    }
}

fn again(blocked: Option<&str>) -> Button<'_> {
    let button = Button::new("Look again").icon(icons::ARROWS_CLOCKWISE);
    button.blocked(blocked)
}

/// What the Claude does itself, once it can.
pub fn began(seat: &Seat) -> String {
    format!(
        "{} does it when its turn is over. The chat shows what comes of it.",
        seat.who
    )
}
