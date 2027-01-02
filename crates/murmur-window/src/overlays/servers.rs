//! The MCP servers of an agent. It is what `/mcp` and `claude mcp` are in Claude Code. The
//! machine of the agent reads and changes them, and no key comes back from it. The page has
//! the same in `parts/servers.js`.

use eframe::egui::{Id, Key, ScrollArea, Ui};
use murmur_proto::{
    ClaudeChange, ClaudeParts, ClaudeScope, DriveAsk, DriveReply, Failure, McpServer, Request,
    SERVERS_NOTE, Secret,
};

use super::{
    Next, Overlay,
    pin::PinPrompt,
    servers_form::{Chosen, Form},
    servers_row::{Pressed, row},
};
use crate::{
    app::App,
    driving::{Doing, Parting, Seat},
    icons,
    kit::{self, Button, Checked},
    text::{clean, one_line},
    theme::{self, Tone},
    views::fleet,
};

pub(super) const WAITS: &str = "murmur waits for the machine of the agent";

/// What the machine says before it does something.
struct Question {
    change: ClaudeChange,
    lines: Vec<String>,
    is_secret: bool,
    password: String,
}

pub struct ServersSheet {
    seat: Seat,
    found: Option<ClaudeParts>,
    failure: Option<Failure>,
    /// The number of what was asked, until its answer is there.
    asked: Option<u64>,
    /// What was asked to change.
    wanted: Option<ClaudeChange>,
    question: Option<Question>,
    form: Option<Box<Form>>,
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
    super::servers_form::secrets().chain([password])
}

pub fn open(app: &mut App, seat: Seat) {
    let is_locked = app.seat_is_locked(&seat);
    let sheet = Overlay::Servers(Box::new(ServersSheet::new(seat)));
    app.overlay = Some(match is_locked {
        true => Overlay::Pin(PinPrompt::before(sheet)),
        false => sheet,
    });
}

impl ServersSheet {
    fn new(seat: Seat) -> Self {
        Self {
            seat,
            found: None,
            failure: None,
            asked: None,
            wanted: None,
            question: None,
            form: None,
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
        (self.question, self.form) = (None, None);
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
        if let Some(question) = &self.question {
            return match &question.change {
                ClaudeChange::RemoveServer { name, .. } => {
                    format!("Remove {}?", one_line(name, 80))
                }
                ClaudeChange::PutServer { name, .. } => format!("Save {}?", one_line(name, 80)),
                _ => format!("MCP servers: {}", self.seat.who),
            };
        }
        match &self.form {
            Some(form) => form.title(),
            None => format!("MCP servers: {}", self.seat.who),
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, &self.title()) {
            return Next::Close;
        }
        if app.seat_is_locked(&self.seat) {
            open(app, self.seat.clone());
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
        if !found.is_live {
            let words = "The agent does not say how they stand. This is what its files say.";
            kit::sign(ui, icons::CLOCK, words, Tone::Plain);
        }
        if found.servers.is_empty() {
            kit::text(
                ui,
                "This agent has no MCP servers",
                theme::medium(theme::BODY),
                None,
            );
            kit::note(ui, SERVERS_NOTE);
        }
        let mut pressed = None;
        for one in &found.servers {
            let row = kit::well(ui, |ui| row(self, ui, one, &found, blocked));
            pressed = row.or(pressed);
        }
        kit::controls(ui, |ui| {
            let add = Button::new("Add a server").icon(icons::PLUS).primary();
            if ui.add(add.blocked(blocked)).clicked() {
                self.edit(None);
            }
            let again = Button::new("Look again").icon(icons::ARROWS_CLOCKWISE);
            if ui.add(again.blocked(blocked)).clicked() {
                self.is_stale = true;
            }
        });
        match pressed {
            Some(Pressed::Does(change)) => self.change(app, change, true, ""),
            Some(Pressed::Asks(change)) => self.change(app, change, false, ""),
            Some(Pressed::Edit(one)) => self.edit(Some(&one)),
            Some(Pressed::Login(name)) => {
                self.login = (self.login.as_ref() != Some(&name)).then_some(name);
            }
            Some(Pressed::Unfold(scope, name)) => {
                let one = Some((scope, name));
                self.unfolded = match self.unfolded == one {
                    true => None,
                    false => one,
                };
            }
            None => {}
        }
        Next::Stay
    }

    fn edit(&mut self, one: Option<&McpServer>) {
        self.form = Some(Box::new(Form::new(one)));
        self.done.clear();
        self.failure = None;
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

/// What the Claude does itself, once it can.
pub fn began(seat: &Seat) -> String {
    format!(
        "{} does it when its turn is over. The chat shows what comes of it.",
        seat.who
    )
}

impl Question {
    /// Whether to do it, once that was said.
    fn show(&mut self, ui: &mut Ui, blocked: Option<&str>) -> Option<bool> {
        kit::text(ui, "What happens:", theme::medium(theme::BODY), None);
        for line in &self.lines {
            kit::note(ui, format!("• {}", clean(line)));
        }
        let mut is_entered = false;
        if self.is_secret {
            let help = "Something new can run on that machine, so the PIN is not enough.";
            let field = Checked::new("server-password", "Murmur password")
                .secret()
                .help(Some(help))
                .show(ui, &mut self.password);
            is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        }
        let lacks = self.is_secret && self.password.is_empty();
        let blocked = blocked.or(lacks.then_some("Enter your murmur password first"));
        let (label, is_danger) = match self.change {
            ClaudeChange::RemoveServer { .. } => ("Remove it", true),
            _ => ("Save it", false),
        };
        let chosen = ends(ui, label, is_danger, blocked);
        match is_entered && blocked.is_none() {
            true => Some(true),
            false => chosen,
        }
    }
}

/// The end of a step: to go on, or back to the one before.
pub(super) fn ends(
    ui: &mut Ui,
    label: &str,
    is_danger: bool,
    blocked: Option<&str>,
) -> Option<bool> {
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let button = Button::new(label).blocked(blocked);
            let button = match is_danger {
                true => button.danger(),
                false => button.primary(),
            };
            let goes = ui.add(button).clicked();
            let is_back = ui.add(Button::new("Back")).clicked();
            (goes || is_back).then_some(goes)
        })
    })
}
