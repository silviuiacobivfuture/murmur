//! People, rooms and requests of the net, in the terminal. Others wrote most of it, so all
//! of it is cleaned.

use murmur_proto::{KnockInfo, NetAsked, NetPerson, NetState};

use crate::{
    ids::short,
    look::{Look, State, Tone, duration},
    text::{clean, clean_lines, indent},
};

fn add(text: &mut String, look: &Look, line: &str) {
    *text += indent(line, 2, look.width).trim_end();
    text.push('\n');
}

pub fn person(look: &Look, one: &NetPerson) -> String {
    let name = match &one.name {
        Some(name) => name.to_string(),
        None => "Somebody who shows no name".into(),
    };
    let source = match &one.account {
        Some(account) => clean(account),
        None => one.address.ip().to_string(),
    };
    let mut text = format!(
        "{}  {}\n",
        look.paint(Tone::Strong, &name),
        look.paint(Tone::Quiet, &source)
    );
    for room in &one.rooms {
        let owner = match &room.owner {
            Some(owner) => format!(", owned by {owner}"),
            None => String::new(),
        };
        add(&mut text, look, &format!("Room {}{owner}", room.name));
        if !room.about.is_empty() {
            add(&mut text, look, &format!("  {}", clean_lines(&room.about)));
        }
    }
    text
}

fn wanted(millis: Option<u64>) -> String {
    match millis {
        Some(millis) => format!("Wanted for {}", duration(millis / 1000)),
        None => "Wanted until one of you ends it".into(),
    }
}

/// What somebody asks this Human for.
pub fn knock(look: &Look, one: &KnockInfo) -> String {
    let (id, who) = (short(one.id), &one.name);
    let title = match &one.agent_for {
        None => format!("{who} asks to join this room"),
        Some(room) => format!("{who} asks you for an agent, in their room {room}"),
    };
    let mut text = format!(
        "{}  {}  {}\n",
        look.paint(Tone::Strong, &title),
        look.paint(Tone::Quiet, &look.time(one.at)),
        look.paint(Tone::Quiet, &id),
    );
    let source = clean(&one.source);
    let line = format!("Nobody checked the name {who}. The net says: {source}");
    add(&mut text, look, &line);
    let why = match one.why.is_empty() {
        true => "the reason is hidden until you log in".into(),
        false => clean_lines(&one.why),
    };
    add(&mut text, look, &format!("For: {why}"));
    if one.agent_for.is_some() {
        add(&mut text, look, &wanted(one.millis));
    }
    let next = format!(
        "`murmur around accept {id}` says yes, `murmur around refuse {id}` says no. With \
         `--block` you get no more requests from them."
    );
    add(&mut text, look, &look.commands(Tone::Quiet, &next));
    text
}

fn state(state: NetState) -> State {
    match state {
        NetState::Waits => ("○", "waits for an answer", Tone::Warn),
        NetState::Away => (
            "○",
            "not reachable now, murmur tries again by itself",
            Tone::Warn,
        ),
        NetState::Refused => ("✗", "refused", Tone::Bad),
        NetState::Ready => ("✓", "they said yes", Tone::Good),
        NetState::Coming => ("✓", "they said yes, and enter your room", Tone::Good),
        NetState::Expired => ("·", "nobody answered in time", Tone::Quiet),
        NetState::Busy => ("✗", "they take no more requests now", Tone::Bad),
        NetState::NameTaken => ("✗", "somebody in that room has your name", Tone::Bad),
        NetState::Gone => ("·", "it is not offered any more", Tone::Quiet),
    }
}

/// What this Human asked somebody for.
pub fn asked(look: &Look, one: &NetAsked) -> String {
    let title = match (&one.person, one.is_agent) {
        (Some(who), true) => format!("You asked {who} for an agent in your room {}", one.room),
        _ => format!("You asked to join the room {}", one.room),
    };
    let (symbol, word, tone) = state(one.state);
    let mut text = format!(
        "{}  {}  {}  {}\n",
        look.paint(Tone::Strong, &title),
        look.paint(Tone::Quiet, &look.time(one.at)),
        look.paint(Tone::Quiet, &one.id),
        look.paint(tone, &format!("{symbol} {word}")),
    );
    add(&mut text, look, &format!("For: {}", clean_lines(&one.why)));
    if one.is_agent {
        add(&mut text, look, &wanted(one.millis));
    }
    if !one.answer.is_empty() {
        let answer = format!("Answer: {}", clean_lines(&one.answer));
        add(&mut text, look, &answer);
    }
    let id = &one.id;
    let next = match one.state {
        NetState::Ready => format!("`murmur around enter {id}` enters the room."),
        NetState::NameTaken => {
            "Ask again with another name: `murmur around ask-join --as <name>`.".into()
        }
        NetState::Waits | NetState::Away | NetState::Coming => {
            format!("`murmur around take-back {id}` takes it back.")
        }
        NetState::Refused | NetState::Expired | NetState::Busy | NetState::Gone => {
            format!("`murmur around take-back {id}` puts it away.")
        }
    };
    add(&mut text, look, &look.commands(Tone::Quiet, &next));
    text
}
