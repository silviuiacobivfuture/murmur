//! What the controls of the gallery show.

use crate::kit::{Ask, Change, Refused, Updating, Versioned};

pub fn machine<'a>(name: &'a str, version: &'a str, update: Option<Updating<'a>>) -> Versioned<'a> {
    Versioned {
        name,
        is_this: false,
        human: None,
        version,
        away: None,
        waits: None,
        update,
    }
}

pub fn change() -> Ask<'static> {
    Ask {
        title: "api@desk wants to change what needs your yes",
        changes: &[Change {
            what: "@shop: Approvals between members",
            from: "Ask",
            to: "Auto",
        }],
        why: Some("We ask you about 40 messages a day."),
        is_agent: true,
        effects: Some((
            "From then on, without asking you:",
            &[
                "api, web → review",
                "api, review, the lead → web",
                "web, review, the lead → api",
            ],
        )),
        rest: Some("everybody outside @shop."),
        on: Some("desk"),
        yes: "Yes, change it",
        no: Some("No"),
        ..Ask::default()
    }
}

pub fn leaving() -> Ask<'static> {
    Ask {
        title: "Leave the room shop?",
        effects: Some((
            "This is its last machine, so all of it is lost:",
            &["3 agents and their messages", "12 files on the clipboard"],
        )),
        typed: Some(("shop", "the room")),
        on: Some("desk"),
        yes: "Leave the room",
        is_danger: true,
        ..Ask::default()
    }
}

/// What the daemon decides, the window mirrors. This stands in for it.
pub fn wrong_name(name: &str) -> Option<Refused> {
    let refused = |what: &str, why: &str, instead: &str| {
        Some(Refused {
            what: what.into(),
            why: why.into(),
            instead: Some(instead.into()),
        })
    };
    let is_sign = |sign: char| !(sign.is_ascii_lowercase() || sign.is_ascii_digit() || sign == '-');
    match name {
        "" => refused("A name is needed", "Others find the room by it.", "shop"),
        "lead" => refused(
            "\"lead\" has a meaning already",
            "It always means the agent that leads.",
            "api",
        ),
        "web" => refused(
            "\"web\" is taken",
            "Another agent on desk has this name.",
            "web-2",
        ),
        _ if name.contains(is_sign) => {
            let better = name.to_lowercase().replace(is_sign, "-");
            refused(
                "This has signs that names cannot have",
                "Names are lowercase letters, digits and hyphens.",
                better.trim_matches('-'),
            )
        }
        _ => None,
    }
}
