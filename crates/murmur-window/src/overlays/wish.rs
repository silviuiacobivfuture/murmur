//! An agent that people ask each other for: the question, the no and the yes. The yes needs
//! the murmur password, as each access does.

mod words_of;

use eframe::egui::{
    Frame, Key, KeyboardShortcut, Margin, Modifiers, Role, ScrollArea, TextEdit, Ui, WidgetInfo,
};
use murmur_core::{Address, Label};
use murmur_proto::{
    Danger, Failure, LoginAsk, MAX_WHY, PeopleAsk, Request, Secret, ShareLevel, WishInfo,
};

use self::words_of::{can, risk};
use super::{
    Next, Overlay, focus_once,
    give::{about, choice, explain, has_password, one, refusal, tick},
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Checked},
    persons::wishes::Wishing,
    share::words,
    text,
    theme::{self, Tone},
};

const HOUR: u64 = 3_600_000;
pub(super) const TIMES: [(Option<u64>, &str); 4] = [
    (Some(HOUR), "1 hour"),
    (Some(8 * HOUR), "8 hours"),
    (Some(7 * 24 * HOUR), "7 days"),
    (None, "Until one of us ends it"),
];

enum What {
    Ask(Label),
    Refuse(Box<WishInfo>),
    Lend(Box<WishInfo>),
}

pub struct WishSheet {
    what: What,
    /// The ID of the room. Empty for the shown one.
    room: Option<String>,
    why: String,
    agent: Option<Address>,
    level: ShareLevel,
    millis: Option<u64>,
    trusted: Vec<Danger>,
    password: String,
    failure: Option<Failure>,
    is_waiting: bool,
    focused: bool,
}

/// The agents of this Human in the shown room, with what each works on.
fn own(app: &App) -> Vec<(Address, String)> {
    let status = app.model.status.iter();
    let machines = status.flat_map(|status| &status.machines);
    let own = machines.filter(|one| !one.is_foreign);
    let all = own.flat_map(|machine| {
        machine.agents.iter().map(|agent| {
            let who = Address {
                agent: agent.name.clone(),
                machine: machine.name.clone(),
            };
            (who, text::one_line(&agent.title, 80))
        })
    });
    all.collect()
}

impl WishSheet {
    fn new(what: What, room: Option<String>) -> Self {
        Self {
            what,
            room,
            why: String::new(),
            agent: None,
            level: ShareLevel::View,
            millis: None,
            trusted: Vec::new(),
            password: String::new(),
            failure: None,
            is_waiting: false,
            focused: false,
        }
    }

    pub fn ask(of: &Label) -> Overlay {
        Overlay::Wish(Box::new(Self::new(What::Ask(of.clone()), None)))
    }

    pub fn refuse(wish: &WishInfo, room: &str) -> Overlay {
        let what = What::Refuse(Box::new(wish.clone()));
        Overlay::Wish(Box::new(Self::new(what, Some(room.to_owned()))))
    }

    pub fn lend(wish: &WishInfo, room: &str) -> Overlay {
        let what = What::Lend(Box::new(wish.clone()));
        Overlay::Wish(Box::new(Self {
            millis: wish.millis,
            ..Self::new(what, Some(room.to_owned()))
        }))
    }

    fn who(&self) -> String {
        match &self.what {
            What::Ask(of) => of.to_string(),
            What::Refuse(wish) | What::Lend(wish) => words::person(wish.person.as_ref()),
        }
    }

    pub fn refused(&mut self, failure: Failure) {
        (self.is_waiting, self.focused) = (false, false);
        self.failure = Some(failure);
    }

    fn missing(&self, app: &App) -> Option<&'static str> {
        if self.is_waiting {
            return Some("Working on it");
        }
        if self.room.as_ref().is_some_and(|room| !app.is_here(room)) {
            return Some("The room of this request is not on the screen");
        }
        match self.what {
            What::Ask(_) if self.why.trim().is_empty() => Some("Say what the agent is for first"),
            What::Ask(_) | What::Refuse(_) if self.why.trim().len() > MAX_WHY => {
                Some("The text is too long")
            }
            What::Lend(_) if self.agent.is_none() => Some("Choose an agent first"),
            What::Lend(_) if self.password.is_empty() => Some("Enter your murmur password first"),
            _ => None,
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let who = self.who();
        let (title, label) = match &self.what {
            What::Ask(_) => (format!("Ask {who} for an agent"), "Ask".to_owned()),
            What::Refuse(_) => (format!("Say no to {who}?"), "Say no".into()),
            What::Lend(_) => {
                let label = self.agent.as_ref().map(|agent| format!("Lend {agent}"));
                let label = label.unwrap_or_else(|| "Lend".into());
                (format!("Lend {who} an agent"), label)
            }
        };
        if super::title(ui, &title) {
            return Next::Close;
        }
        let mut next = Next::Stay;
        let below = theme::control(ui) + 28.0;
        ScrollArea::vertical()
            .id_salt("wish")
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                // Rings and surfaces go a little beyond the words.
                kit::indented(ui, 8.0, |ui| {
                    ui.set_max_width(ui.available_width() - 8.0);
                    next = self.body(app, ui, &who);
                    if let Some(failure) = &self.failure {
                        refusal(ui, failure, &who, &app.this_machine_name());
                    }
                });
            });
        if next == Next::Close {
            return next;
        }
        let missing = self.missing(app);
        let blocked = app.model.blocked().or(missing);
        let mut main = Button::new(&label).primary().blocked(blocked);
        if matches!(self.what, What::Lend(_)) && self.level != ShareLevel::View {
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
            self.send(app, who);
        }
        Next::Stay
    }

    fn body(&mut self, app: &mut App, ui: &mut Ui, who: &str) -> Next {
        match &self.what {
            What::Ask(_) => {
                let words = format!(
                    "{who} reads your reason. Then they say no, or choose one of their agents and \
                     what you can do with it."
                );
                kit::note(ui, words);
                self.reason(ui, "What do you need the agent for?");
                self.times(ui, None);
                let words = "You can work with the agent in this room. Both of you can end it at \
                             any time.";
                kit::note(ui, words);
            }
            What::Refuse(_) => {
                kit::note(
                    ui,
                    format!("{who} gets no agent, and reads what you write here."),
                );
                self.reason(ui, "Why not? You can leave it empty");
            }
            What::Lend(wish) => {
                let wish = wish.clone();
                return self.choose(app, ui, &wish, who);
            }
        }
        Next::Stay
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
            focus_once(&mut self.focused, &response);
        });
    }

    fn times(&mut self, ui: &mut Ui, asked: Option<(u64, &str)>) {
        let asked = asked.map(|(millis, who)| {
            let now = text::now();
            let time = text::span(now, now + millis);
            (Some(millis), format!("{time}, as {who} asked"))
        });
        let usual = TIMES.iter().map(|(time, name)| (*time, (*name).to_owned()));
        let all: Vec<_> = asked.into_iter().chain(usual).collect();
        choice(ui, "For how long?", |ui| {
            // What was asked for can be one of the usual times, which is then there once.
            let mut is_found = false;
            for (time, name) in all {
                let is_it = self.millis == time && !is_found;
                is_found |= is_it;
                if one(ui, false, is_it, &name, "") {
                    self.millis = time;
                }
            }
        });
    }

    fn choose(&mut self, app: &mut App, ui: &mut Ui, wish: &WishInfo, who: &str) -> Next {
        kit::well(ui, |ui| {
            ui.set_width(ui.available_width());
            let font = theme::medium(theme::SMALL);
            kit::text(ui, format!("{who} needs it for:"), font, None);
            kit::note(ui, text::clean(&wish.why));
        });
        let all = own(app);
        // One that left the room meanwhile cannot be lent.
        self.agent
            .take_if(|agent| !all.iter().any(|(who, _)| who == agent));
        choice(ui, "Which agent?", |ui| {
            for (agent, title) in &all {
                let is_it = self.agent.as_ref() == Some(agent);
                if one(ui, false, is_it, &agent.to_string(), title) {
                    self.agent = Some(agent.clone());
                }
            }
            if all.is_empty() {
                kit::note(ui, "You have no agent in this room.");
            }
        });
        let start = Button::new("Start a new agent first").icon(icons::PLUS);
        if ui.add(start.blocked(app.model.blocked())).clicked() {
            // The request stays in the Inbox.
            app.new_agent();
            return Next::Close;
        }
        choice(ui, &format!("What can {who} do with it?"), |ui| {
            for level in ShareLevel::ALL {
                if one(ui, false, self.level == level, level.name(), can(level)) {
                    self.level = level;
                }
            }
        });
        kit::note(ui, format!("{who} does not see your other agents."));
        self.times(ui, wish.millis.map(|millis| (millis, who)));
        if self.level == ShareLevel::Full {
            self.dangers(ui);
        }
        let agent = self.agent.as_ref();
        let agent = agent.map_or_else(|| "The agent".into(), Address::to_string);
        let (title, lines) = risk(self.level, who, &agent);
        explain(ui, self.level != ShareLevel::View, title, lines);
        let field = Checked::new("lend password", "Your murmur password").secret();
        field.show(ui, &mut self.password);
        if !has_password(app) {
            let words = "You have no murmur password yet. Choose one in Settings first.";
            kit::sign(ui, icons::WARNING, words, Tone::Warn);
        }
        Next::Stay
    }

    fn dangers(&mut self, ui: &mut Ui) {
        choice(ui, "These still ask you", |ui| {
            let all = [
                Danger::StartUnasked,
                Danger::LooserPolicy,
                Danger::RemoveAgent,
            ];
            for danger in all {
                let is_trusted = self.trusted.contains(&danger);
                if tick(ui, !is_trusted, words::danger(danger), about(danger)) {
                    match is_trusted {
                        true => self.trusted.retain(|one| *one != danger),
                        false => self.trusted.push(danger),
                    }
                }
            }
        });
    }

    fn send(&mut self, app: &mut App, who: String) {
        (self.failure, self.is_waiting) = (None, true);
        let why = self.why.trim().to_owned();
        let (wishing, request) = match &self.what {
            What::Ask(of) => {
                let (of, millis) = (of.clone(), self.millis);
                let ask = PeopleAsk::AskAgent { of, why, millis };
                let Ok(name) = who.parse() else { return };
                (Wishing::Ask(name), Request::People(ask))
            }
            What::Refuse(wish) => {
                let ask = PeopleAsk::Refuse { wish: wish.id, why };
                (Wishing::Refuse(who), Request::People(ask))
            }
            What::Lend(_) => {
                // It is held no longer than needed.
                let password = Secret(std::mem::take(&mut self.password));
                let once = false;
                let proof = Request::Login(LoginAsk::In { password, once });
                (Wishing::Password(who), proof)
            }
        };
        app.act(wishing.into(), request);
    }
}

/// The password was right, so the agent is lent on the same connection.
pub fn proved(app: &mut App) {
    let Some(Overlay::Wish(sheet)) = &app.overlay else {
        // The Human left the sheet meanwhile, so nothing is lent.
        return;
    };
    let (What::Lend(wish), Some(agent), true) = (&sheet.what, &sheet.agent, sheet.is_waiting)
    else {
        return;
    };
    let ask = PeopleAsk::Lend {
        wish: wish.id,
        agent: agent.clone(),
        level: sheet.level,
        millis: sheet.millis,
        trusted: match sheet.level {
            ShareLevel::Full => sheet.trusted.clone(),
            ShareLevel::View | ShareLevel::Answer => Vec::new(),
        },
    };
    let wishing = Wishing::Lend(sheet.who(), agent.clone());
    app.act(wishing.into(), Request::People(ask));
}
