//! Why what is written cannot be sent now, and what will happen to it.

use murmur_core::{Policy, Recipient};

use crate::{app::App, theme::Tone, views::talk::Draft};

pub fn cannot_send(app: &App, with: &Recipient, draft: &Draft) -> Option<&'static str> {
    if draft.sending {
        Some("It is being sent")
    } else if let Some(reason) = nobody(app, with) {
        Some(reason)
    } else if let Some(edit) = &draft.edit {
        let is_empty = draft.text.trim().is_empty() && edit.files == 0;
        is_empty
            .then_some("Write something first")
            .or(app.model.blocked())
    } else if draft.is_empty() {
        Some("Write something or attach a file first")
    } else if app.command_in(with, &draft.text).is_some() {
        let files = (!draft.files.is_empty()).then_some("A command takes no files. Remove them");
        files.or(app.cannot_run(with, &draft.text))
    } else {
        app.given.blocked(&draft.files).or(app.model.blocked())
    }
}

/// Why a message would reach nobody.
pub fn nobody(app: &App, with: &Recipient) -> Option<&'static str> {
    match with {
        Recipient::Agent(_) if !app.model.is_gone(with) => None,
        Recipient::Agent(_) => Some("This agent was removed from this room"),
        Recipient::Group(_) if app.model.status.is_none() => None,
        Recipient::Group(name) if app.model.count_in(name) > 0 => None,
        Recipient::Group(_) => Some("No agent gets this now"),
    }
}

/// What will happen to the message, before it is sent.
pub fn explain(app: &App, with: &Recipient, text: &str) -> (String, Tone) {
    if app.command_in(with, text).is_some() {
        return ("Runs in the agent, as you".into(), Tone::Plain);
    }
    if let Some(reason) = nobody(app, with) {
        return (reason.into(), Tone::Warn);
    }
    let address = match with {
        Recipient::Agent(address) => address,
        Recipient::Group(name) => {
            let about = app.model.about_group(name).to_lowercase();
            return (format!("Sent as you to {about}"), Tone::Plain);
        }
    };
    match app.model.agent(address) {
        Some((_, agent)) if agent.policy.policy == Policy::Block => (
            "This agent blocks messages, so it will be rejected".into(),
            Tone::Warn,
        ),
        Some((machine, _)) if !machine.online => (
            format!("{} is offline, so it will wait", machine.name),
            Tone::Warn,
        ),
        Some((_, agent)) if agent.policy.policy == Policy::Inbox => (
            "Sent as you. The agent reads it on its next turn".into(),
            Tone::Plain,
        ),
        _ => (
            "Sent as you. Shift+Enter for a new line".into(),
            Tone::Plain,
        ),
    }
}
