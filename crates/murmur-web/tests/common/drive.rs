//! What can be set and run in an agent, as its machine answers about it. Also used by the
//! tests of the window, so that both show the same.

use murmur_proto::{
    AgentCommand, AgentState, CommandRun, CommandSource, DriveAsk, DriveReply, DriveWay, Effort,
    Reply, RunState, Tune, TuneOf, Usable, usable,
};

pub struct Driving {
    pub state: AgentState,
    pub room: Tune,
    /// Answers all but a look with this.
    pub refuse: Option<murmur_proto::Failure>,
}

impl Default for Driving {
    fn default() -> Self {
        Self {
            state: state(),
            room: Tune::default(),
            refuse: None,
        }
    }
}

pub fn tune(model: &str, effort: Option<Effort>) -> Tune {
    Tune {
        model: Some(model.into()),
        effort,
    }
}

/// An agent with a few commands of each kind, and one that ran.
pub fn state() -> AgentState {
    let command = |(name, about, source): (&str, &str, CommandSource)| AgentCommand {
        name: name.into(),
        about: about.into(),
        source,
        usable: usable(name, source),
    };
    let all = [
        ("clear", "Start a new conversation", CommandSource::BuiltIn),
        (
            "compact",
            "Free up context by a summary",
            CommandSource::BuiltIn,
        ),
        (
            "context",
            "Show what fills the context",
            CommandSource::BuiltIn,
        ),
        ("effort", "Set how hard it thinks", CommandSource::BuiltIn),
        ("model", "Set the model", CommandSource::BuiltIn),
        ("rename", "Rename the conversation", CommandSource::BuiltIn),
        ("release", "Prepare a release", CommandSource::Own),
        (
            "shop:prices",
            "Check all prices of the shop",
            CommandSource::Plugin,
        ),
    ];
    let ran = CommandRun {
        id: "r0".into(),
        command: "context".into(),
        words: String::new(),
        at: super::now() - 2 * super::MINUTE,
        by: None,
        state: RunState::Done {
            text: "81k of 200k tokens are used.".into(),
            is_cut: false,
            at: super::now() - 2 * super::MINUTE,
        },
    };
    AgentState {
        conversation: "ab12".into(),
        way: DriveWay::Live,
        now: tune("sonnet", Some(Effort::High)),
        commands: all.into_iter().map(command).collect(),
        runs: vec![ran],
        ..AgentState::default()
    }
}

pub fn answer(driving: &mut Driving, ask: &DriveAsk) -> Reply {
    let state = &mut driving.state;
    let is_look = matches!(ask, DriveAsk::Look { .. } | DriveAsk::Room);
    if let Some(failure) = driving.refuse.clone().filter(|_| !is_look) {
        return Reply::Failed(failure);
    }
    Reply::Drive(match ask {
        DriveAsk::Look { .. } => DriveReply::State(Box::new(state.clone())),
        DriveAsk::Set { agent, set } => {
            if state.way == DriveWay::Restart && !set.sure {
                let lines = vec![restarts(agent)];
                return Reply::Drive(DriveReply::Restarts { lines });
            }
            match &set.of {
                TuneOf::Agent => {
                    state.chosen.agent = set.tune.clone();
                    state.now = set.tune.or(&state.now);
                }
                TuneOf::Subagents => state.chosen.subagents = set.tune.clone(),
                TuneOf::Subagent(id) => {
                    state.chosen.each.insert(id.clone(), set.tune.clone());
                }
            }
            DriveReply::Set
        }
        DriveAsk::Run { agent, run }
            if state.way == DriveWay::Restart && run.command == "model" =>
        {
            DriveReply::Restarts {
                lines: vec![restarts(agent)],
            }
        }
        DriveAsk::Run { run, .. } => {
            let id = format!("r{}", state.runs.len());
            state.runs.push(CommandRun {
                id: id.clone(),
                command: run.command.clone(),
                words: run.words.clone(),
                at: super::now(),
                by: None,
                state: RunState::Waits,
            });
            DriveReply::Began { id }
        }
        DriveAsk::Room => DriveReply::Room {
            tune: driving.room.clone(),
        },
        DriveAsk::SetRoom { tune } => {
            driving.room = tune.clone();
            DriveReply::Set
        }
        DriveAsk::Listen { .. } | DriveAsk::Tell { .. } | DriveAsk::Ran { .. } => {
            return Reply::Done;
        }
    })
}

fn restarts(agent: &murmur_core::Address) -> String {
    format!("{agent} starts again for this. It keeps its conversation.")
}

/// Whether a command is in the list and does not run from murmur.
pub fn is_blocked(state: &AgentState, name: &str) -> bool {
    let mut all = state.commands.iter();
    all.any(|one| one.name == name && matches!(one.usable, Usable::Blocked { .. }))
}
