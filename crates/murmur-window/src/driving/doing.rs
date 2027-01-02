//! What the Human sets and runs in an agent. For an agent that somebody shares, the same is
//! only asked for, see `share/guest.rs`.

use murmur_core::Recipient;
use murmur_proto::{
    DriveAsk, DriveReply, Failure, GuestAct, Reply, Request, RunAsk, SetAsk, Tune, TuneOf, Typed,
    typed,
};

use super::{Later, Seat};
use crate::{
    action::Action,
    app::App,
    overlays::{Overlay, ask_first::AskFirst, pin::PinPrompt, servers},
    share::{Guesting, To},
};

/// What a sheet about the parts of an agent asks, such as its MCP servers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parting {
    Look,
    /// What somebody pasted.
    Read,
    Change {
        sure: bool,
    },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Doing {
    Set {
        seat: Seat,
        of: TuneOf,
        tune: Tune,
        /// It was typed as a command in the chat, which is empty then.
        is_typed: bool,
    },
    Run {
        seat: Seat,
        command: String,
        is_typed: bool,
    },
    /// A new conversation.
    Fresh {
        seat: Seat,
        words: String,
        is_typed: bool,
    },
    Parts {
        seat: Seat,
        /// The sheet with this number waits for it.
        number: u64,
        what: Parting,
    },
    /// With what new agents start.
    NewAgents(Tune),
}

impl From<Doing> for Action {
    fn from(doing: Doing) -> Self {
        Self::Driving(Box::new(doing))
    }
}

/// What was chosen, in the words of a sentence.
fn said(tune: &Tune) -> String {
    match tune.is_empty() {
        true => "the usual model and effort".into(),
        false => tune.words(),
    }
}

impl Doing {
    pub fn failed(&self) -> String {
        match self {
            Self::Set { seat, .. } => format!("The model of {} is unchanged", seat.who),
            Self::Run {
                command, is_typed, ..
            } => match is_typed {
                true => format!("/{command} did not run. Your text is kept"),
                false => format!("/{command} did not run"),
            },
            Self::Fresh { seat, .. } => Later::Fresh.failed(seat),
            Self::Parts { seat, .. } => format!("The MCP servers of {} are unchanged", seat.who),
            Self::NewAgents(_) => "What new agents start with is unchanged".into(),
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::Set { seat, of, tune, .. } => {
                let whose = match of {
                    TuneOf::Agent => seat.who.to_string(),
                    TuneOf::Subagents => format!("Subagents of {}", seat.who),
                    TuneOf::Subagent(_) => format!("The subagent of {}", seat.who),
                };
                format!("{whose}: {}", said(tune))
            }
            Self::Run { command, .. } => {
                format!("/{command} runs. The chat shows what comes of it")
            }
            Self::Fresh { seat, .. } => {
                let who = &seat.who;
                format!("{who} begins a new conversation when its turn is over")
            }
            Self::Parts { seat, .. } => format!("The MCP servers of {} are changed", seat.who),
            Self::NewAgents(tune) => format!("New agents start with {}", said(tune)),
        }
    }
}

/// What `/model` and `/effort` choose: the other one of the two stays.
fn tune_of(before: &Tune, command: &str, words: &str) -> Tune {
    let mut tune = before.clone();
    match command {
        "model" => tune.model = (words != "default").then(|| words.to_owned()),
        _ => tune.effort = murmur_proto::Effort::from_word(words),
    }
    tune
}

impl App {
    /// The command in a text, and the agent of the chat that can run it.
    pub(crate) fn command_in<'a>(
        &self,
        with: &Recipient,
        text: &'a str,
    ) -> Option<(Seat, &'a str, &'a str)> {
        let Typed::Command { name, words } = typed(text) else {
            return None;
        };
        Some((self.seat(with)?, name, words))
    }

    /// Why a command cannot run at this moment.
    pub(crate) fn cannot_run(&self, with: &Recipient, text: &str) -> Option<&'static str> {
        let (seat, name, words) = self.command_in(with, text)?;
        if super::panel_of(&seat, name, words).is_some() {
            return None;
        }
        if self.seat_is_off(&seat).is_some() {
            return Some("Its machine cannot be reached. Commands do not wait");
        }
        let is_known = self.seat_is_locked(&seat) || self.driving.state(&seat).is_some();
        (!is_known).then_some("Asking which commands it has")
    }

    /// Returns whether it is on its way. The text stays until it began.
    pub(crate) fn run_command(&mut self, seat: Seat, command: &str, words: &str) -> bool {
        if self.seat_is_locked(&seat) {
            self.overlay = Some(Overlay::Pin(PinPrompt::unlock()));
            return false;
        }
        let Some(state) = self.driving.state(&seat) else {
            return false;
        };
        if super::fresh::is_fresh(state, &seat, command) {
            return self.ask_fresh(seat, words.trim().to_owned(), true);
        }
        let run = RunAsk {
            command: command.to_owned(),
            words: words.trim().to_owned(),
            conversation: state.conversation.clone(),
        };
        if let Some(key) = seat.shared.clone() {
            let guest = Guesting {
                text: Some(To::Agent(seat.who.clone())),
                failed: format!("/{command} did not run"),
                ..asks(key, &seat, String::new())
            };
            let agent = seat.who.agent.clone();
            self.guest_act(guest, GuestAct::Run { agent, run });
            return true;
        }
        let agent = seat.who.clone();
        let command = command.to_owned();
        let request = Request::Drive(DriveAsk::Run { agent, run });
        let is_typed = true;
        let doing = Doing::Run {
            seat,
            command,
            is_typed,
        };
        self.act(doing.into(), request)
    }

    pub(crate) fn set_tune(&mut self, seat: Seat, of: TuneOf, tune: Tune) {
        if let Some(key) = seat.shared.clone() {
            let done = format!("{}: {}", seat.who, said(&tune));
            let guest = asks(key, &seat, done);
            let sure = false;
            let agent = seat.who.agent.clone();
            let set = SetAsk { of, tune, sure };
            return self.guest_act(guest, GuestAct::Set { agent, set });
        }
        let (action, request) = setting(seat, of, tune, (false, false));
        self.act(action, request);
    }

    pub(crate) fn is_setting(&self) -> bool {
        self.is_pending(|action| {
            matches!(action, Action::Driving(doing) if matches!(**doing, Doing::Set { .. } | Doing::NewAgents(_)))
        })
    }

    /// Returns the failure if it is still to be shown.
    pub(crate) fn driving_refused(&mut self, doing: &Doing, failure: Failure) -> Option<Failure> {
        match doing {
            Doing::Parts { number, what, .. } => {
                if let Some(Overlay::Servers(sheet)) = &mut self.overlay
                    && sheet.asked_for(*number)
                {
                    sheet.refused(failure);
                    return None;
                }
                return matches!(what, Parting::Change { .. }).then_some(failure);
            }
            Doing::Run { seat, is_typed, .. } | Doing::Fresh { seat, is_typed, .. } => {
                // What is shown of it is not true any more.
                self.driving.read_again(seat);
                if *is_typed {
                    let with = Recipient::Agent(seat.who.clone());
                    self.talk.sent(&with, false);
                }
            }
            Doing::Set { seat, .. } => self.driving.read_again(seat),
            Doing::NewAgents(_) => self.driving.read_new_agents(),
        }
        Some(failure)
    }

    /// Returns whether to say that it worked.
    pub(crate) fn driven(&mut self, doing: Doing, reply: Reply) -> bool {
        if let Doing::Parts { seat, number, what } = doing {
            return self.parts_answered(&seat, number, what, reply);
        }
        let restarts = match reply {
            Reply::Drive(DriveReply::Restarts { lines } | DriveReply::Asks { lines, .. }) => {
                Some(lines)
            }
            _ => None,
        };
        match doing {
            Doing::Parts { .. } => false,
            Doing::NewAgents(_) => {
                self.driving.read_new_agents();
                true
            }
            Doing::Fresh {
                seat,
                words,
                is_typed,
            } => self.fresh_answered(seat, words, is_typed, restarts),
            Doing::Run {
                seat,
                command,
                is_typed,
            } => {
                let with = Recipient::Agent(seat.who.clone());
                self.driving.read_again(&seat);
                if !is_typed {
                    return true;
                }
                let Some(lines) = restarts else {
                    self.talk.sent(&with, true);
                    // A chat shows it itself.
                    return self.herdr.is_open;
                };
                self.talk.sent(&with, false);
                let text = self.talk.drafts.get(&with).map(|draft| draft.text.clone());
                let text = text.unwrap_or_default();
                if let Typed::Command { words, .. } = typed(&text) {
                    let before = self.driving.state(&seat);
                    let before = before.map(|state| state.chosen.agent.clone());
                    let tune = tune_of(&before.unwrap_or_default(), &command, words.trim());
                    self.overlay = Some(restart(seat, TuneOf::Agent, tune, lines, true));
                }
                false
            }
            Doing::Set {
                seat,
                of,
                tune,
                is_typed,
            } => {
                self.driving.read_again(&seat);
                if let Some(lines) = restarts {
                    self.overlay = Some(restart(seat, of, tune, lines, is_typed));
                    return false;
                }
                if is_typed {
                    self.talk.sent(&Recipient::Agent(seat.who), true);
                }
                true
            }
        }
    }
}

impl App {
    /// Returns whether to say that it worked, as `driven` does.
    fn parts_answered(&mut self, seat: &Seat, number: u64, what: Parting, reply: Reply) -> bool {
        let Reply::Drive(reply) = reply else {
            return false;
        };
        // The status of the agent names its servers too.
        self.driving.read_again(seat);
        if let Some(Overlay::Servers(sheet)) = &mut self.overlay
            && sheet.asked_for(number)
        {
            sheet.answered(reply);
            return false;
        }
        if matches!(reply, DriveReply::Began { .. }) {
            self.notices.done(servers::began(seat), None);
            return false;
        }
        what == Parting::Change { sure: true }
    }
}

/// What a guest asks for in an agent.
fn asks(key: String, seat: &Seat, done: String) -> Guesting {
    Guesting {
        key,
        who: seat.who.clone(),
        text: None,
        item: None,
        wish: String::new(),
        failed: format!("The model of {} is unchanged", seat.who),
        done,
    }
}

fn setting(
    seat: Seat,
    of: TuneOf,
    tune: Tune,
    (sure, is_typed): (bool, bool),
) -> (Action, Request) {
    let request = Request::Drive(DriveAsk::Set {
        agent: seat.who.clone(),
        set: SetAsk {
            of: of.clone(),
            tune: tune.clone(),
            sure,
        },
    });
    let doing = Doing::Set {
        seat,
        of,
        tune,
        is_typed,
    };
    (doing.into(), request)
}

/// Asks before an agent starts again.
fn restart(seat: Seat, of: TuneOf, tune: Tune, lines: Vec<String>, is_typed: bool) -> Overlay {
    let title = format!("Start {} again?", seat.who);
    let on = seat.who.machine.to_string();
    let (action, request) = setting(seat, of, tune, (true, is_typed));
    Overlay::AskFirst(Box::new(AskFirst {
        effects: Some(("What happens:".into(), lines)),
        on: Some(on),
        is_danger: false,
        ..AskFirst::new(title, "Start it again", action, request)
    }))
}

#[cfg(test)]
mod tests {
    use murmur_proto::Effort;

    use super::*;

    #[test]
    fn one_command_leaves_what_the_other_one_chose() {
        let before = Tune {
            model: Some("opus".into()),
            effort: Some(Effort::High),
        };
        let model = tune_of(&before, "model", "sonnet");
        assert_eq!(model.words(), "sonnet, high");
        assert_eq!(tune_of(&before, "model", "default").words(), "high");
        assert_eq!(tune_of(&before, "effort", "low").words(), "opus, low");
        assert_eq!(tune_of(&before, "effort", "auto").words(), "opus");
    }
}
