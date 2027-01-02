//! A change that waits, in one line and as a whole.

use murmur_proto::{Author, ChangeInfo, Status};

use super::facts::{effects, facts};
use crate::{
    look::{Look, Tone},
    text::{clean, indent},
};

/// "api@desk asks for a change", and the same for the others.
pub fn wisher(info: &ChangeInfo) -> String {
    if matches!(info.change, Some(murmur_proto::Change::Typed { .. })) {
        return match &info.by {
            Author::Agent(agent) => format!("Typed in {agent}@{}", info.machine),
            _ => format!("Typed in a Claude on {}", info.machine),
        };
    }
    match &info.by {
        Author::Agent(agent) => format!("{agent}@{} asks for a change", info.machine),
        Author::Human => "You asked for a change".into(),
        Author::Somebody => format!("Somebody on {} asks for a change", info.machine),
    }
}

/// In one line, for lists.
pub fn title(info: &ChangeInfo, status: Option<&Status>) -> String {
    let what = match &info.change {
        Some(murmur_proto::Change::Typed { command, .. }) => clean(command),
        Some(change) => facts(None, change, status).line(),
        None => "only a newer murmur can show it".into(),
    };
    format!("{}: {what}", wisher(info))
}

/// All about a change that waits.
pub fn card(look: &Look, info: &ChangeInfo, status: Option<&Status>, id: &str) -> String {
    let mut text = format!(
        "{}  {}\n",
        look.paint(Tone::Warn, &format!("? {}", wisher(info))),
        look.paint(Tone::Strong, id)
    );
    text += &format!("  At {}\n", look.time(info.at));
    match &info.change {
        Some(change) => {
            text += &effects(
                look,
                &facts(Some(look), change, status),
                info.outcome.as_ref(),
            );
        }
        None => {
            let words = "This machine cannot show it. Update murmur here, or say no.";
            text += &indent(words, 2, look.width);
        }
    }
    // In one paragraph, or its lines could pass for those around it.
    let why = clean(&info.why);
    if !why.trim().is_empty() {
        text += &indent(
            &format!("Why, as they say: “{}”", why.trim()),
            2,
            look.width,
        );
    }
    if let Some(blocked) = &info.blocked {
        let words = format!(
            "A yes is not possible now: {}. Fix: {}.",
            clean(&blocked.message),
            clean(&blocked.fix)
        );
        text += &look.paint(Tone::Bad, &indent(&words, 2, look.width));
    }
    text
}
