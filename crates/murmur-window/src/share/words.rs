//! The words for a room that two people control, the same as in `page/share/words.js`.
//! What another machine sent is only ever shown as text.

use murmur_core::Label;
use murmur_proto::{Danger, Failure, GuestAct, ShareInfo, ShareLevel, ShareRefusal};

use crate::{icons, look, text};

const MINUTE: u64 = 60_000;

/// What the other person may do, for the line on top of the owner's room.
pub fn may(level: ShareLevel) -> &'static str {
    match level {
        ShareLevel::View => "can view",
        ShareLevel::Answer => "can view and answer",
        ShareLevel::Full => "has full access",
    }
}

/// The same for the one on top of a borrowed room.
pub fn you_may(level: ShareLevel) -> &'static str {
    match level {
        ShareLevel::View => "You can only view",
        ShareLevel::Answer => "You can answer",
        ShareLevel::Full => "Full access",
    }
}

/// The latest name that a person has. Without one there is still somebody.
pub fn person(human: Option<&Label>) -> String {
    human.map_or_else(
        || "another person".into(),
        |name| text::one_line(name.as_str(), 64),
    )
}

/// How much is left, by the clock that counts, which is that of the owner's machine.
pub fn left(until: u64, clock: u64) -> String {
    match until.saturating_sub(clock) {
        0..MINUTE => "under a minute left".into(),
        _ => format!("{} left", text::span(clock, until)),
    }
}

/// How much is left of what this Human gave.
pub fn time_of(share: &ShareInfo) -> String {
    let until = share.until.map(|until| left(until, text::now()));
    until.unwrap_or_else(|| "until you end it".into())
}

/// 22:40 today, and with the day if it is another one.
pub fn end(until: u64) -> String {
    match text::day(until) == text::day(text::now()) {
        true => text::clock(until),
        false => text::local(until, "%a %-d %b, %H:%M"),
    }
}

pub fn danger(danger: Danger) -> &'static str {
    match danger {
        Danger::StartUnasked => "Start an agent",
        Danger::LooserPolicy => "Make a policy less strict",
        Danger::RemoveAgent => "Remove an agent",
    }
}

fn failure(code: &str, message: String, why: String, fix: String) -> Failure {
    Failure {
        code: code.into(),
        message,
        why,
        fix,
    }
}

/// Why an owner's machine refused a guest: what, why and what to do.
pub fn refused(refused: ShareRefusal, owner: &str, room: &str) -> Failure {
    match refused {
        ShareRefusal::Expired => failure(
            "share.expired",
            format!("your access to the room {room} of {owner} is over"),
            "the time that it was given for has ended".into(),
            format!("ask {owner} for access again"),
        ),
        ShareRefusal::OtherMachine => failure(
            "share.other_machine",
            "your access does not count on that machine".into(),
            format!("{owner} gave access to other machines only"),
            format!("ask {owner} to add this machine"),
        ),
        ShareRefusal::Level(level) => failure(
            "share.level",
            format!("this needs “{}”", level.name()),
            format!("{owner} gave you less than that"),
            format!("ask {owner} to change your access, or to do it"),
        ),
        ShareRefusal::NoAccess => failure(
            "share.no_access",
            format!("{owner} ended your access to the room {room}"),
            "the owner can end it at any time".into(),
            format!("ask {owner} if you still need it"),
        ),
    }
}

/// The codes of what somebody else answered before.
const ALREADY: [&str; 3] = [
    "approval.already_decided",
    "dialog.closed",
    "message.unknown",
];

/// The same failure in the words of a guest, if the owner was faster.
pub fn guest_failure(before: Failure, owner: &str) -> Failure {
    match ALREADY.contains(&before.code.as_str()) {
        true => failure(
            &before.code,
            "this was answered already".into(),
            format!("you and {owner} both see it, and the first answer counts"),
            "nothing".into(),
        ),
        false => before,
    }
}

/// Why access was not given, in plain words. What is not known stays as the daemon said it.
pub fn not_given(before: &Failure, name: &str, this_machine: &str) -> Option<Failure> {
    let code = before.code.as_str();
    let say = |message: &str, why: &str, fix: &str| {
        Some(failure(code, message.into(), why.into(), fix.into()))
    };
    match code {
        "pair.rejected" | "proof.wrong_password" | "password.of_room" => say(
            "this is not your murmur password",
            "nothing was shared",
            "type it again",
        ),
        "pair.throttled" | "proof.wait" | "proof.paused" | "password.guessed" => {
            let fix = match before.why.chars().any(|letter| letter.is_ascii_digit()) {
                true => format!(
                    "try again later. {}",
                    text::sentence(before.why.clone(), &[])
                ),
                false => "try again in some minutes".into(),
            };
            say(
                "too many wrong passwords",
                "murmur now waits, so that nobody can guess it",
                &fix,
            )
        }
        "login.needed"
        | "login.password"
        | "control.password_needed"
        | "proof.missing"
        | "proof.password" => say(
            "murmur needs your password for this",
            "access is given only with it, each time",
            "type it and try again",
        ),
        "password.none" => say(
            "you have no murmur password yet",
            "access is given only with it",
            "choose one in Settings, under Password",
        ),
        "password.behind" | "proof.behind" => say(
            "your password changed on another machine",
            &format!("{this_machine} does not know the new one yet"),
            "enter the password from before the change in Settings",
        ),
        "share.no_such_guest" | "human.unknown" => say(
            &format!("{name} is not in this room any more"),
            "access is only for a person who is in the room",
            &format!("invite {name} again"),
        ),
        "human.not_yours" | "machine.not_yours" => say(
            "one of these machines is not yours",
            "you can share only your own machines",
            "go back and choose the machines again",
        ),
        "machine.unknown" => say(
            "one of these machines left the room",
            "murmur does not know it any more",
            "go back and choose the machines again",
        ),
        _ => None,
    }
}

/// What a guest had done: an icon, the words, and the agent if it names one. The terminal
/// says the same in `murmur room people NAME`.
pub fn done(act: Option<&GuestAct>) -> (&'static str, String, Option<&Label>) {
    let yes = |allow: bool| match allow {
        true => (icons::CHECK, "Allowed"),
        false => (icons::X, "Denied"),
    };
    let said = |words: &str| text::one_line(words, 300);
    let Some(act) = act else {
        let words = "Something that only a newer murmur knows";
        return (icons::USER_CHECK, words.into(), None);
    };
    match act {
        GuestAct::Decide { allow, .. } => {
            let (glyph, word) = yes(*allow);
            (glyph, format!("{word} a message"), None)
        }
        GuestAct::Reply { text, .. } => {
            let words = format!("Answered a question: {}", said(text));
            (icons::CHAT_TEXT, words, None)
        }
        GuestAct::Dialog {
            reply: murmur_proto::DialogReply::Allow(allow),
            ..
        } => {
            let (glyph, word) = yes(*allow);
            (glyph, format!("{word} what Claude asked"), None)
        }
        GuestAct::Dialog { .. } => (icons::CHAT_TEXT, "Answered what Claude asked".into(), None),
        GuestAct::Write { agent, text } => {
            let words = format!("Wrote to {agent}: {}", said(text));
            (icons::PAPER_PLANE_RIGHT, words, Some(agent))
        }
        GuestAct::Start { agent, .. } => (icons::ROBOT, format!("Started {agent}"), Some(agent)),
        GuestAct::Stop { agent } => (icons::X, format!("Stopped {agent}"), Some(agent)),
        // It has the new name since then.
        GuestAct::Rename { agent, name } => {
            let words = format!("Renamed {agent} to {name}");
            (icons::PENCIL_SIMPLE, words, Some(name))
        }
        GuestAct::Policy { agent, policy } => {
            let word = look::policy(*policy).word;
            let words = format!("Set the policy of {agent} to {word}");
            (icons::HAND_PALM, words, Some(agent))
        }
        GuestAct::Run { agent, run } => {
            let words = format!("Ran /{} in {agent}", said(&run.command));
            (icons::LIGHTNING, words, Some(agent))
        }
        GuestAct::Set { agent, set } => {
            let words = match set.tune.is_empty() {
                true => format!("Gave {agent} its usual model back"),
                false => format!("Set the model of {agent}: {}", said(&set.tune.words())),
            };
            (icons::GEAR, words, Some(agent))
        }
        GuestAct::Remove { agent } => (icons::TRASH, format!("Removed {agent}"), Some(agent)),
    }
}
