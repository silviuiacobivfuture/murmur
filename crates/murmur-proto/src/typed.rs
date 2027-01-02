//! What somebody typed after `/murmur` in a Claude, and what only the Human may do. An agent
//! can make it look typed, so nothing of it is believed: it waits for a yes like a change.
//!
//! The words that the Human sees are made here, from the request itself, and the machine
//! that runs it makes them once more. So they cannot say something else than what happens.

use murmur_core::{Label, show_command};

use crate::{
    ArrangeAsk, Change, NamedChange, Needs, NextLead, PageAsk, Request, RouteAsk, Sender,
    SubagentAsk,
};

/// A yes counts for this long after it was typed.
pub const TYPED_MILLIS: u64 = 60 * 60 * 1000;
/// Of one machine, whichever of its agents they come from.
pub const MAX_OPEN_TYPED: usize = 5;
pub const MAX_TYPED_AN_HOUR: usize = 20;
/// The Human has to read all of it on a phone.
const MAX_COMMAND: usize = 4000;

/// In quotes, in one line. Nothing in it can look like the end of it.
fn quoted(text: &str) -> String {
    format!(
        "\"{}\"",
        show_command(&text.replace('\\', "\\\\").replace('"', "\\\""))
    )
}

impl PageAsk {
    fn command(&self) -> Option<String> {
        Some(match self {
            Self::Move { to: Some(machine) } => format!("web move {machine}"),
            Self::Move { to: None } => "web move --auto".into(),
            Self::Never { machine, never } => {
                format!("web never {machine}{}", if *never { "" } else { " --off" })
            }
            Self::EndAll { keep: None } => "web end --all".into(),
            // Only a notice on a screen leads to the first.
            Self::Known { .. } | Self::EndAll { keep: Some(_) } | Self::SignIn { .. } => {
                return None;
            }
        })
    }
}

impl Request {
    /// The command that does this. `None` if nobody can allow it later: it needs more than
    /// a login, answers something, or has a part that the words would not show.
    pub fn command(&self) -> Option<String> {
        if self.rule().needs != Needs::Login {
            return None;
        }
        let command = match self {
            Self::Send {
                from: Sender::User,
                to,
                text,
                files,
                reply_to,
                why,
                next,
                together,
            } if next.is_empty() => {
                let mut words = format!("send {to} {}", quoted(text));
                for file in files {
                    words += &format!(" --file {}", quoted(file.to_str()?));
                }
                if let Some(id) = reply_to {
                    let author: String = id
                        .author
                        .0
                        .iter()
                        .take(8)
                        .map(|b| format!("{b:02x}"))
                        .collect();
                    words += &format!(" --reply-to {author}-{}", id.sequence);
                }
                if !why.is_empty() {
                    words += &format!(" --why {}", quoted(why));
                }
                if !together {
                    words += " --ask-each";
                }
                words
            }
            Self::Subagents(SubagentAsk::Tell {
                agent,
                subagent,
                text,
                through,
            }) => {
                let through = if *through { " --through-agent" } else { "" };
                let (subagent, text) = (quoted(subagent), quoted(text));
                format!("send {agent} --to-subagent {subagent} {text}{through}")
            }
            Self::RenameMachine { machine, name } => format!("machines rename {machine} {name}"),
            Self::DismissAgent { agent, next } => match next {
                None => format!("agents remove {agent}"),
                Some(NextLead::Agent(next)) => format!("agents remove {agent} --next {next}"),
                Some(NextLead::Nobody) => format!("agents remove {agent} --next nobody"),
            },
            Self::Arrange(ArrangeAsk::RenameAgent { agent, name }) => match name {
                Some(name) => format!("agents rename {agent} {name}"),
                // Only a page from before 0.8 asks for this.
                None => format!("agents rename {agent}"),
            },
            Self::NameHuman { name } => format!("humans name {name}"),
            Self::CancelInvitation { human: Some(human) } => format!("invite {human} --cancel"),
            Self::CancelInvitation { human: None } => "invite --cancel".into(),
            Self::SetWeb { enabled } => {
                format!("web {}", if *enabled { "enable" } else { "disable" })
            }
            Self::RevokePhone { phone } => format!("web end {phone}"),
            Self::Page(ask) => return ask.command(),
            Self::WaitForLead => "lead --wait".into(),
            Self::Update { machines } if machines.is_empty() => "update --everywhere".into(),
            Self::Update { machines } => {
                let named = machines.iter().map(|name| format!(" --machine {name}"));
                format!("update{}", named.collect::<String>())
            }
            Self::Route(RouteAsk::Set { always_ask: true }) => "router always".into(),
            Self::Route(RouteAsk::Set { always_ask: false }) => "router unsure".into(),
            _ => return None,
        };
        (command.chars().count() <= MAX_COMMAND).then_some(command)
    }
}

impl NamedChange {
    /// What was typed on `machine`, as a question to the Human.
    pub fn typed(machine: Label, request: &Request) -> Option<Self> {
        Some(Self::Typed {
            machine,
            command: request.command()?,
            request: serde_json::to_string(request).ok()?,
        })
    }
}

impl<A, M> Change<A, M> {
    /// The request that was typed, if the words say exactly what it does.
    pub fn request(&self) -> Option<Request> {
        let Self::Typed {
            command, request, ..
        } = self
        else {
            return None;
        };
        let read: Request = serde_json::from_str(request).ok()?;
        let is_all = serde_json::to_string(&read).is_ok_and(|again| again == *request);
        (is_all && read.command().as_ref() == Some(command)).then_some(read)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]

    use super::*;
    use crate::{EntryId, Passage, Secret};

    fn send(text: &str) -> Request {
        Request::Send {
            from: Sender::User,
            to: "web@laptop".parse().unwrap(),
            text: text.into(),
            files: vec!["/a b/c".into()],
            reply_to: Some(EntryId {
                author: murmur_core::MachineId([0xab; 32]),
                sequence: 7,
            }),
            why: "so".into(),
            next: String::new(),
            together: false,
        }
    }

    #[test]
    fn the_words_say_all_that_a_request_does() {
        let words = send("one\n\"two\" \\ \u{202e}three").command().unwrap();
        assert_eq!(
            words,
            "send web@laptop \"one ⏎ \\\"two\\\" \\\\ [U+202E]three\" --file \"/a b/c\" \
             --reply-to abababababababab-7 --why \"so\" --ask-each"
        );
        let mut more = send("x");
        if let Request::Send { next, .. } = &mut more {
            *next = "and then".into();
        }
        assert_eq!(more.command(), None, "a part that no word shows");
        assert_eq!(send(&"x".repeat(MAX_COMMAND)).command(), None);
    }

    #[test]
    fn nothing_waits_that_needs_more_than_a_login() {
        let machine: Label = "desk".parse().unwrap();
        let secret = || Secret("x".into());
        let agent = || "api@desk".parse().unwrap();
        for request in [
            Request::Leave,
            Request::RemoveMachine {
                machine: machine.clone(),
            },
            Request::PairPhone,
            Request::ResetPin {
                password: secret(),
                new: None,
            },
            Request::AllowStart { allowed: true },
            Request::RestartAgent { agent: agent() },
            Request::SetLead { agent: agent() },
            Request::DismissAgent {
                agent: agent(),
                next: Some(NextLead::Agent(agent())),
            },
        ] {
            assert_eq!(request.command(), None, "{request:?}");
        }
        for request in [
            send("x"),
            Request::DismissAgent {
                agent: agent(),
                next: None,
            },
            Request::Update { machines: vec![] },
            Request::WaitForLead,
        ] {
            let rule = request.rule();
            assert!(rule.needs == Needs::Login && rule.passage != Passage::Refused);
            let change = NamedChange::typed(machine.clone(), &request).unwrap();
            assert_eq!(change.request(), Some(request));
        }
    }
}
