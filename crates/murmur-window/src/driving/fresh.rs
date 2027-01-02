//! A new conversation and a smaller context for an agent, from a menu or from the chat.

use murmur_core::Recipient;
use murmur_proto::{AgentState, ClaudeScreen, DriveAsk, FreshAsk, Request, RunAsk};

use super::{Doing, Seat};
use crate::{
    app::App,
    overlays::{Overlay, ask_first::AskFirst, pin::PinPrompt},
};

/// What needs the conversation of now, which is asked for first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Later {
    Compact,
    Fresh,
}

impl Later {
    pub fn failed(self, seat: &Seat) -> String {
        match self {
            Self::Compact => "/compact did not run".into(),
            Self::Fresh => format!("{} is in the same conversation as before", seat.who),
        }
    }
}

/// The part of the panel that a typed command opens.
pub fn panel_of(seat: &Seat, command: &str, words: &str) -> Option<ClaudeScreen> {
    let screen = ClaudeScreen::of_command(command)?;
    let is_panel = matches!(
        screen,
        ClaudeScreen::Usage
            | ClaudeScreen::Status
            | ClaudeScreen::Servers
            | ClaudeScreen::Memory
            | ClaudeScreen::Skills
    );
    (seat.shared.is_none() && is_panel && words.trim().is_empty()).then_some(screen)
}

/// Whether the command begins a new conversation. A machine with an older murmur does not
/// know that, and says so itself.
pub(super) fn is_fresh(state: &AgentState, seat: &Seat, command: &str) -> bool {
    let context = Some(ClaudeScreen::Context);
    let is_it = ClaudeScreen::of_command(command) == context;
    let is_known = state.commands.iter().any(|one| one.screen == context);
    seat.shared.is_none() && is_it && is_known
}

fn order(
    seat: Seat,
    conversation: String,
    words: String,
    (sure, is_typed): (bool, bool),
) -> (Doing, Request) {
    let request = Request::Drive(DriveAsk::Fresh {
        agent: seat.who.clone(),
        fresh: FreshAsk {
            conversation,
            words: words.clone(),
            sure,
        },
    });
    let doing = Doing::Fresh {
        seat,
        words,
        is_typed,
    };
    (doing, request)
}

impl App {
    /// Looks at the agent, then does it.
    pub(crate) fn look_then(&mut self, seat: Seat, later: Later) {
        if self.seat_is_locked(&seat) {
            self.overlay = Some(Overlay::Pin(PinPrompt::unlock()));
            return;
        }
        if let Some(off) = self.seat_is_off(&seat) {
            self.notices.refused(off);
            return;
        }
        self.driving.read_again(&seat);
        self.driving.later = Some((seat, later));
    }

    pub(super) fn do_later(&mut self, seat: Seat, later: Later) {
        let Some(state) = self.driving.state(&seat) else {
            return;
        };
        if later == Later::Fresh {
            self.ask_fresh(seat, String::new(), false);
            return;
        }
        let run = RunAsk {
            command: "compact".into(),
            words: String::new(),
            conversation: state.conversation.clone(),
        };
        let agent = seat.who.clone();
        let doing = Doing::Run {
            seat,
            command: run.command.clone(),
            is_typed: false,
        };
        self.act(doing.into(), Request::Drive(DriveAsk::Run { agent, run }));
    }

    /// The machine of the agent says first what stays and what goes. Returns whether it is
    /// on its way.
    pub(super) fn ask_fresh(&mut self, seat: Seat, words: String, is_typed: bool) -> bool {
        let Some(state) = self.driving.state(&seat) else {
            return false;
        };
        let conversation = state.conversation.clone();
        let (doing, request) = order(seat, conversation, words, (false, is_typed));
        self.act(doing.into(), request)
    }

    /// `lines` are there if it asks first. Returns whether to say that it worked.
    pub(super) fn fresh_answered(
        &mut self,
        seat: Seat,
        words: String,
        is_typed: bool,
        lines: Option<Vec<String>>,
    ) -> bool {
        let state = self.driving.state(&seat);
        let conversation = state.map(|state| state.conversation.clone());
        if is_typed {
            let with = Recipient::Agent(seat.who.clone());
            self.talk.sent(&with, lines.is_none());
        }
        let Some(lines) = lines else {
            self.driving.read_again(&seat);
            return true;
        };
        let title = format!("Begin a new conversation in {}?", seat.who);
        let on = seat.who.machine.to_string();
        let conversation = conversation.unwrap_or_default();
        let (doing, request) = order(seat, conversation, words, (true, is_typed));
        self.overlay = Some(Overlay::AskFirst(Box::new(AskFirst {
            effects: Some(("What happens:".into(), lines)),
            on: Some(on),
            is_danger: false,
            ..AskFirst::new(title, "Begin it", doing.into(), request)
        })));
        false
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn seat(shared: Option<&str>) -> Seat {
        Seat {
            who: "api@desk".parse().unwrap(),
            shared: shared.map(Into::into),
        }
    }

    #[test]
    fn a_panel_is_for_the_own_agents_only() {
        let own = seat(None);
        let usage = Some(ClaudeScreen::Usage);
        assert_eq!(panel_of(&own, "usage", ""), usage);
        assert_eq!(panel_of(&own, "cost", " "), usage);
        assert_eq!(panel_of(&own, "status", ""), Some(ClaudeScreen::Status));
        assert_eq!(panel_of(&own, "mcp", ""), Some(ClaudeScreen::Servers));
        assert_eq!(panel_of(&own, "memory", ""), Some(ClaudeScreen::Memory));
        assert_eq!(panel_of(&own, "help", ""), Some(ClaudeScreen::Skills));
        for (command, words) in [
            ("usage", "x"),
            ("clear", ""),
            ("context", ""),
            ("mcp", "enable db"),
        ] {
            assert_eq!(panel_of(&own, command, words), None, "{command}");
        }
        assert_eq!(panel_of(&seat(Some("ann")), "usage", ""), None);
    }

    /// An older murmur does not list a screen, so its own refusal is shown.
    #[test]
    fn only_a_machine_that_knows_it_gets_the_order() {
        let mut state = AgentState::default();
        assert!(!is_fresh(&state, &seat(None), "clear"));
        state.commands.push(murmur_proto::AgentCommand {
            name: "clear".into(),
            about: String::new(),
            source: murmur_proto::CommandSource::BuiltIn,
            usable: murmur_proto::Usable::Runs,
            screen: Some(ClaudeScreen::Context),
        });
        for name in ["clear", "new", "reset"] {
            assert!(is_fresh(&state, &seat(None), name), "{name}");
        }
        assert!(!is_fresh(&state, &seat(None), "compact"));
        assert!(!is_fresh(&state, &seat(Some("ann")), "clear"));
    }
}
