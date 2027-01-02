//! What the Human says to people on the net: what to show them, what to ask for, and the
//! answer. Who gets an invitation by it needs the murmur password.

mod words_of;

use eframe::egui::{
    Frame, Key, KeyboardShortcut, Margin, Modifiers, Role, ScrollArea, TextEdit, Ui, WidgetInfo,
};
use murmur_proto::{
    AroundAsk, Failure, KnockInfo, LoginAsk, MAX_WHY, NetAsked, NetPerson, NetRoom, Request, Secret,
};

use super::{
    Next, Overlay,
    give::{choice, has_password, one, refusal, tick},
    wish::TIMES,
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Checked},
    persons::around::Near,
    text,
    theme::{self, Tone},
    views::cards,
};

pub enum What {
    /// Show this Human's name.
    FindMe,
    ShowRoom,
    Join(NetPerson, NetRoom),
    Agent(NetPerson),
    Enter(NetAsked),
    Yes(KnockInfo),
    No(KnockInfo),
}

pub struct AroundSheet {
    what: What,
    /// The ID of the room of a request.
    room: Option<String>,
    name: String,
    why: String,
    millis: Option<u64>,
    block: bool,
    password: String,
    failure: Option<Failure>,
    is_waiting: bool,
}

/// Nobody checked the name, so what the net says stands beside it.
pub fn whose(source: &str) -> String {
    let source = text::clean(source);
    format!("Nobody checked this name. The net says: {source}")
}

fn called(person: &NetPerson) -> String {
    match &person.name {
        Some(name) => name.to_string(),
        None => "The owner".into(),
    }
}

impl AroundSheet {
    /// `name` is what the field for a name has at first.
    pub fn open(what: What, room: Option<String>, name: String) -> Overlay {
        Overlay::Around(Box::new(Self {
            what,
            room,
            name,
            why: String::new(),
            millis: None,
            block: false,
            password: String::new(),
            failure: None,
            is_waiting: false,
        }))
    }

    pub fn refused(&mut self, failure: Failure) {
        (self.is_waiting, self.failure) = (false, Some(failure));
    }

    fn needs_password(&self) -> bool {
        matches!(self.what, What::Agent(_) | What::Yes(_))
    }

    fn missing(&self, app: &App) -> Option<&'static str> {
        if self.is_waiting {
            return Some("Working on it");
        }
        if self.room.as_ref().is_some_and(|room| !app.is_here(room)) {
            return Some("The room of this request is not on the screen");
        }
        let has_name = matches!(self.what, What::FindMe | What::Join(..) | What::Enter(_));
        if has_name && self.name.trim().is_empty() {
            return Some("Enter a name first");
        }
        let why = self.why.trim();
        match &self.what {
            _ if why.len() > MAX_WHY => Some("The text is too long"),
            What::Join(..) if why.is_empty() => Some("Say why you want to join first"),
            What::Agent(_) if why.is_empty() => Some("Say what the agent is for first"),
            _ if self.needs_password() && self.password.is_empty() => {
                Some("Enter your murmur password first")
            }
            _ => None,
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, label) = self.words(app);
        if super::title(ui, &title) {
            return Next::Close;
        }
        let below = theme::control(ui) + 28.0;
        ScrollArea::vertical()
            .id_salt("around")
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                // Rings and surfaces go a little beyond the words.
                kit::indented(ui, 8.0, |ui| {
                    ui.set_max_width(ui.available_width() - 8.0);
                    self.body(app, ui);
                    if let Some(failure) = &self.failure {
                        refusal(ui, failure, "", &app.this_machine_name());
                    }
                });
            });
        let blocked = app.model.blocked().or(self.missing(app));
        let mut main = Button::new(&label).primary().blocked(blocked);
        if matches!(self.what, What::No(_)) {
            main = main.grave();
        }
        let (is_on, is_back) = kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let main = ui.add(main).clicked();
                (main, ui.add(Button::new("Cancel")).clicked())
            })
        });
        if is_back {
            return Next::Close;
        }
        if is_on && blocked.is_none() {
            self.send(app);
        }
        Next::Stay
    }

    fn body(&mut self, app: &App, ui: &mut Ui) {
        match &self.what {
            What::FindMe => {
                kit::note(
                    ui,
                    "Everybody on your net who uses murmur can then see this name, and ask you \
                     for an agent. They see no agent, no machine name and no message. You decide \
                     about each request.",
                );
                self.named(ui, "The name that they see");
            }
            What::ShowRoom => {
                kit::note(
                    ui,
                    "Everybody on your net who uses murmur can then see the name of this room, \
                     its description and your name. They can ask to join. They see nothing of \
                     what is in the room. You decide about each request.",
                );
            }
            What::Join(one, room) => {
                let owner = room.owner.as_ref().or(one.name.as_ref());
                let owner = owner.map_or_else(|| "The owner".into(), ToString::to_string);
                let words = format!(
                    "{owner} reads your name and your reason. If they say yes, you can enter the \
                     room here. There is no code to type."
                );
                kit::note(ui, words);
                self.named(ui, "Your name in that room");
                self.reason(ui, "Why do you want to join?");
            }
            What::Agent(one) => {
                let words = format!(
                    "{} gets an invitation to your room. If they say yes, they enter it, and then \
                     choose the agent and what you can do with it.",
                    called(one)
                );
                kit::note(ui, words);
                let source = one.account.clone();
                let source = source.unwrap_or_else(|| one.address.ip().to_string());
                kit::small(ui, whose(&source));
                self.reason(ui, "What do you need the agent for?");
                choice(ui, "For how long?", |ui| {
                    for (time, name) in TIMES {
                        if one_time(ui, self.millis == time, name) {
                            self.millis = time;
                        }
                    }
                });
            }
            What::Enter(_) => {
                kit::note(
                    ui,
                    "The others there see your name, this machine and its agents that you enable \
                     there. Your other rooms stay as they are.",
                );
                self.named(ui, "The name of this machine in that room");
            }
            What::Yes(knock) => {
                cards::strong(ui, &whose(&knock.source));
                let words = match &knock.agent_for {
                    Some(_) => "This machine enters their room. They get no agent by this. Their \
                                request comes again there, and you choose the agent and the \
                                access."
                        .to_owned(),
                    None => format!(
                        "{} can then write to agents in this room, and bring their own. They get \
                         no access to your agents by this. The invitation is for one machine and \
                         for 1 day.",
                        knock.name
                    ),
                };
                kit::note(ui, words);
            }
            What::No(knock) => {
                let about = format!(
                    "It counts for {}, under any name. They are not told.",
                    text::clean(&knock.source)
                );
                kit::note(ui, format!("{} reads what you write here.", knock.name));
                self.reason(ui, "Why not? You can leave it empty");
                if tick(ui, self.block, "Take no more requests from them", &about) {
                    self.block = !self.block;
                }
            }
        }
        if self.needs_password() {
            let field = Checked::new("around password", "Your murmur password").secret();
            field.show(ui, &mut self.password);
            if !has_password(app) {
                let words = "You have no murmur password yet. Choose one in Settings first.";
                kit::sign(ui, icons::WARNING, words, Tone::Warn);
            }
        }
    }

    fn named(&mut self, ui: &mut Ui, label: &str) {
        Checked::new("around name", label).show(ui, &mut self.name);
    }

    fn reason(&mut self, ui: &mut Ui, label: &str) {
        kit::text(ui, label, theme::medium(theme::SMALL), None);
        let id = ui.scope_id().with("why");
        let has_keys = ui.memory(|memory| memory.has_focus(id));
        let entry = kit::entry(ui, has_keys).inner_margin(Margin::symmetric(12, 10));
        entry.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let edit = TextEdit::multiline(&mut self.why)
                .id(id)
                .frame(Frame::NONE)
                .margin(Margin::ZERO)
                .font(theme::regular(theme::written(ui)))
                .desired_width(f32::INFINITY)
                .desired_rows(3)
                .char_limit(MAX_WHY)
                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                .interactive(!self.is_waiting);
            let response = ui.add(edit);
            response.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, true, label));
        });
    }

    fn send(&mut self, app: &mut App) {
        self.failure = None;
        if self.needs_password() {
            self.is_waiting = true;
            // It is held no longer than needed.
            let password = Secret(std::mem::take(&mut self.password));
            let once = false;
            let proof = Request::Login(LoginAsk::In { password, once });
            app.act(Near::Password.into(), proof);
            return;
        }
        match self.ask() {
            Ok((near, ask)) => {
                self.is_waiting = true;
                app.act_near(near, ask);
            }
            Err(failure) => self.failure = Some(failure),
        }
    }

    fn ask(&self) -> Result<(Near, AroundAsk), Failure> {
        let why = self.why.trim().to_owned();
        let name = || {
            self.name.trim().parse().map_err(|error| Failure {
                code: "name.invalid".into(),
                message: format!("this name cannot be used: {error}"),
                why: "others see it, so it has only letters, digits and a few signs".into(),
                fix: "enter another name".into(),
            })
        };
        Ok(match &self.what {
            What::FindMe => {
                let name: murmur_core::Label = name()?;
                let near = Near::FindMe(Some(name.to_string()));
                (near, AroundAsk::FindMe { name: Some(name) })
            }
            What::ShowRoom => (Near::ShowRoom(true), AroundAsk::ShowRoom { shown: true }),
            What::Join(one, room) => {
                let ask = AroundAsk::AskJoin {
                    address: one.address,
                    machine: one.machine,
                    room: room.clone(),
                    name: name()?,
                    why,
                };
                (Near::Join(room.name.to_string()), ask)
            }
            What::Agent(one) => {
                // Only who shows a name can be asked.
                let of = match &one.name {
                    Some(of) => of.clone(),
                    None => name()?,
                };
                let ask = AroundAsk::AskAgent {
                    address: one.address,
                    machine: one.machine,
                    of,
                    why,
                    millis: self.millis,
                };
                (Near::Agent(called(one)), ask)
            }
            What::Enter(asked) => {
                let (id, machine) = (asked.id.clone(), name()?);
                let near = Near::Enter(asked.room.to_string());
                (near, AroundAsk::Enter { id, machine })
            }
            What::Yes(knock) => {
                let home = knock.agent_for.as_ref().map(ToString::to_string);
                let near = Near::Yes(knock.name.to_string(), home);
                (near, AroundAsk::Yes { knock: knock.id })
            }
            What::No(knock) => {
                let (knock, who, block) = (knock.id, knock.name.to_string(), self.block);
                (Near::No(who, block), AroundAsk::No { knock, why, block })
            }
        })
    }
}

fn one_time(ui: &mut Ui, is_it: bool, name: &str) -> bool {
    one(ui, false, is_it, name, "")
}

/// The password was right, so it is done on the same connection.
pub fn proved(app: &mut App) {
    let room = match &app.overlay {
        Some(Overlay::Around(sheet)) => sheet.room.clone(),
        _ => None,
    };
    let is_here = room.is_none_or(|room| app.is_here(&room));
    let Some(Overlay::Around(sheet)) = &mut app.overlay else {
        // The Human left the sheet meanwhile, so nothing is sent.
        return;
    };
    if !(sheet.is_waiting && sheet.needs_password()) {
        return;
    }
    // Another room came on the screen meanwhile, and the invitation would be to that one.
    if !is_here {
        sheet.is_waiting = false;
        return;
    }
    match sheet.ask() {
        Ok((near, ask)) => app.act_near(near, ask),
        Err(failure) => sheet.refused(failure),
    }
}
