//! Starting agents on any machine, and writing to their subagents: what was asked
//! for, and what comes of it.

use murmur_core::{Address, Label};
use murmur_proto::{
    ControlReply, Failure, Reply, Request, StartAsk, StartLack, StartReply, SubagentAsk,
};

use crate::{
    action::Action,
    app::App,
    control,
    kit::Asking,
    overlays::{
        Overlay,
        ask_first::AskFirst,
        new_agent::{Leads, NewAgent},
    },
    text::one_line,
    views::serving,
};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Starting {
    Look(Label),
    Browse(Label, Option<String>),
    /// One more folder there.
    Allow(Label),
    /// For the list of its folders.
    Folders(Label),
    /// One folder less there, which has this name.
    Narrow(Label, String),
    /// One more folder in which agents can start.
    Widen(Label, String),
    /// Also the yes to a wish.
    New(Label),
    /// To the owner of a machine, who has this name.
    Wish(String),
    /// Who gets no agent.
    No(String),
    Again(Address),
    Show(Address),
    Stop(Address),
    /// To a subagent. `draft` is the one that is then done.
    Tell {
        to: String,
        draft: Option<String>,
    },
}

impl From<Starting> for Action {
    fn from(starting: Starting) -> Self {
        Self::Starting(starting)
    }
}

impl Starting {
    /// Whether the open sheet says what comes of it.
    fn is_of_sheet(&self) -> bool {
        matches!(
            self,
            Self::Look(_) | Self::Browse(..) | Self::Allow(_) | Self::New(_) | Self::Wish(_)
        )
    }

    /// The machine, if it is for the sheet with the folders of it.
    fn of_folders(&self) -> Option<&Label> {
        match self {
            Self::Folders(machine) | Self::Narrow(machine, _) | Self::Widen(machine, _) => {
                Some(machine)
            }
            _ => None,
        }
    }

    pub fn failed(&self) -> String {
        match self {
            Self::Look(machine) | Self::Browse(machine, _) | Self::Folders(machine) => {
                format!("{machine} did not say what it has")
            }
            Self::Allow(machine) | Self::Narrow(machine, _) | Self::Widen(machine, _) => {
                format!("Nothing was changed on {machine}")
            }
            Self::New(machine) => format!("No agent was started on {machine}"),
            Self::Wish(owner) => format!("{owner} was not asked"),
            Self::No(_) => "Your answer did not count".into(),
            Self::Again(agent) => format!("{agent} was not started"),
            Self::Show(agent) => format!("The window of {agent} did not open"),
            Self::Stop(agent) => format!("{agent} was not stopped"),
            Self::Tell { to, .. } => {
                format!("Your message to {to} was not sent. Your text is kept")
            }
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::Look(_) | Self::Browse(..) | Self::Folders(_) => String::new(),
            Self::Narrow(machine, gone) => {
                format!("Agents cannot start in {gone} on {machine} any more")
            }
            Self::Widen(machine, folder) => {
                format!("Agents can start in {folder} on {machine} now")
            }
            Self::Allow(machine) => format!("Agents can start there on {machine} now"),
            Self::New(machine) => format!("Starting an agent on {machine}"),
            Self::Wish(owner) => format!("Asked {owner}"),
            Self::No(who) => format!("You said no to {}", one_line(who, 80)),
            Self::Again(agent) => format!("Starting {agent}"),
            Self::Show(agent) => format!("Opening the window of {agent}"),
            Self::Stop(agent) => format!("Stopped {agent}"),
            Self::Tell { to, .. } => format!("Sent to {to}"),
        }
    }
}

impl App {
    pub(crate) fn ask_start(&mut self, starting: Starting, ask: StartAsk) -> bool {
        self.act(starting.into(), Request::Start(ask))
    }

    /// Opens the sheet for a new agent.
    pub(crate) fn new_agent(&mut self) {
        self.new_agent_on(None, None);
    }

    /// For a new lead, on a machine where one can start now if there is any.
    pub(crate) fn new_lead(&mut self, leads: Leads) {
        let status = self.model.status.iter();
        let own = status.flat_map(|status| serving::own(status));
        let fit: Vec<_> = own.filter(|one| StartLack::of(one).is_none()).collect();
        // This one comes first.
        let this = fit.iter().find(|one| one.is_this);
        let machine = this.or(fit.first()).map(|one| one.name.clone());
        self.new_agent_on(machine, Some(leads));
    }

    /// The same on a machine that is chosen already, and for the place of the lead.
    pub(crate) fn new_agent_on(&mut self, machine: Option<Label>, leads: Option<Leads>) {
        let sheet = match machine {
            Some(machine) => Some(NewAgent::on(machine)),
            None => NewAgent::new(self),
        };
        if let Some(mut sheet) = sheet {
            sheet.leads = leads;
            self.overlay = Some(Overlay::NewAgent(Box::new(sheet)));
        }
    }

    /// Returns the failure if it still has to be shown.
    pub(crate) fn start_refused(
        &mut self,
        starting: &Starting,
        failure: Failure,
    ) -> Option<Failure> {
        if let Some(machine) = starting.of_folders()
            && let Some(Overlay::Folders(sheet)) = &mut self.overlay
            && sheet.is_on(machine)
        {
            sheet.refused(failure);
            return None;
        }
        if !starting.is_of_sheet() {
            return Some(failure);
        }
        if let Some(Overlay::NewAgent(sheet)) = &mut self.overlay
            && sheet.waits_for(starting)
        {
            sheet.refused(failure);
            return None;
        }
        // Nobody waits any more for what there is on a machine.
        let is_reading = matches!(starting, Starting::Look(_) | Starting::Browse(..));
        (!is_reading && failure.code != control::LOCKED).then_some(failure)
    }

    /// Returns whether to say that it worked.
    pub(crate) fn started(&mut self, starting: Starting, reply: Reply) -> bool {
        if let Reply::Control(ControlReply::Permitted { parts }) = &reply
            && let Some(problem) = parts.iter().find_map(|part| part.problem.clone())
        {
            if let Some(failure) = self.start_refused(&starting, problem) {
                self.refused(None, &starting.into(), failure);
            }
            return false;
        }
        if let Some(machine) = starting.of_folders() {
            if let Some(Overlay::Folders(sheet)) = &mut self.overlay
                && sheet.is_on(machine)
            {
                sheet.answered(reply);
            }
            return !matches!(starting, Starting::Folders(_));
        }
        let reply = match reply {
            Reply::Start(reply) => Some(reply),
            _ => None,
        };
        if starting.is_of_sheet() {
            let is_its = |open: &mut Overlay| matches!(open, Overlay::NewAgent(sheet) if sheet.waits_for(&starting));
            let Some(Overlay::NewAgent(mut sheet)) = self.overlay.take_if(is_its) else {
                return !matches!(starting, Starting::Look(_) | Starting::Browse(..));
            };
            sheet.answered(self, reply);
            if self.overlay.is_none() {
                self.overlay = Some(Overlay::NewAgent(sheet));
            }
            return matches!(starting, Starting::Allow(_));
        }
        match (starting, reply) {
            (Starting::Again(agent), Some(StartReply::Begun { id })) => {
                if self.overlay.is_none() {
                    let sheet = NewAgent::begun(agent.machine.clone(), id, Some(agent));
                    self.overlay = Some(Overlay::NewAgent(Box::new(sheet)));
                    return false;
                }
            }
            (
                Starting::Tell {
                    draft: Some(draft), ..
                },
                _,
            ) => {
                self.work.told.remove(&draft);
            }
            _ => {}
        }
        true
    }

    pub(crate) fn start_again(&mut self, agent: Address, window: Option<bool>) {
        let ask = StartAsk::Again {
            agent: agent.clone(),
            window,
        };
        self.ask_start(Starting::Again(agent), ask);
    }

    pub(crate) fn show_window(&mut self, agent: Address) {
        let ask = StartAsk::Show {
            agent: agent.clone(),
        };
        self.ask_start(Starting::Show(agent), ask);
    }

    /// Writes to a subagent, or asks its agent to pass it on.
    pub(crate) fn tell(&mut self, agent: Address, subagent: String, text: String, through: bool) {
        let to = match through {
            true => self.model.title(&agent),
            false => "the subagent".into(),
        };
        let is_typed = self
            .work
            .told
            .get(&subagent)
            .is_some_and(|typed| typed.trim_end() == text);
        let draft = is_typed.then(|| subagent.clone());
        let ask = SubagentAsk::Tell {
            agent,
            subagent,
            text,
            through,
        };
        self.act(Starting::Tell { to, draft }.into(), Request::Subagents(ask));
    }
}

/// Asks before the Claude of an agent ends.
pub fn stop(agent: &Address) -> Overlay {
    let effects = [
        "Its conversation stays, and you can start it again.",
        "Messages wait until then.",
    ];
    let ask = StartAsk::Stop {
        agent: agent.clone(),
    };
    Overlay::AskFirst(Box::new(AskFirst {
        effects: Some((
            "What it does now is interrupted.".into(),
            effects.map(Into::into).into(),
        )),
        on: Some(agent.machine.to_string()),
        asking: Asking::default(),
        ..AskFirst::new(
            format!("Stop {agent}?"),
            "Stop it",
            Starting::Stop(agent.clone()).into(),
            Request::Start(ask),
        )
    }))
}
