//! People on the net who share no room with this Human: who shows something, what was
//! asked, and the cards in the Inbox.

use eframe::egui::{Label, RichText, Ui};
use murmur_proto::{
    AroundAsk, AroundReply, BlockedSource, KnockInfo, NetAsked, NetPerson, NetState,
};

use super::cards;
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    overlays::around::{AroundSheet, What, whose},
    persons::around::Near,
    text,
    theme::{self, Palette, Tone},
};

fn own_name(app: &App) -> String {
    let status = app.model.status.iter();
    let mut humans = status.flat_map(|status| &status.humans);
    let own = humans.find(|human| human.is_you);
    let name = own.and_then(|own| own.name.as_ref());
    name.map_or_else(String::new, ToString::to_string)
}

/// Who owns the room can invite people into it. Without guests nobody has a name yet.
fn is_owner(app: &App) -> bool {
    let status = app.model.status.iter();
    let mut humans = status.flat_map(|status| &status.humans);
    humans
        .find(|human| human.is_you)
        .is_none_or(|own| own.is_owner)
}

fn state(state: NetState) -> (&'static str, &'static str, Tone) {
    match state {
        NetState::Waits => (icons::HOURGLASS, "Waits for an answer", Tone::Plain),
        NetState::Away => {
            let words = "Not reachable now. murmur tries again by itself";
            (icons::WIFI_SLASH, words, Tone::Plain)
        }
        NetState::Refused => (icons::X, "Refused", Tone::Bad),
        NetState::Ready => {
            let words = "They said yes. You can enter the room";
            (icons::CHECK_CIRCLE, words, Tone::Good)
        }
        NetState::Coming => {
            let words = "They said yes, and enter your room";
            (icons::CHECK_CIRCLE, words, Tone::Good)
        }
        NetState::Expired => (icons::CLOCK, "Nobody answered in time", Tone::Plain),
        NetState::Busy => (icons::PROHIBIT, "They take no more requests now", Tone::Bad),
        NetState::NameTaken => {
            let words = "Somebody in that room has your name. Ask again with another one";
            (icons::WARNING, words, Tone::Warn)
        }
        NetState::Gone => (icons::X, "They do not offer this any more", Tone::Plain),
    }
}

/// The part in Rooms.
pub fn part(app: &mut App, ui: &mut Ui) {
    app.want_near();
    ui.add_space(4.0);
    kit::heading(ui, "People on your net");
    let near = &app.persons.near;
    let (is_looking, has_looked) = (near.is_looking, near.found.is_some());
    let failure = near.failure.as_ref().map(|one| text::clean(&one.message));
    let blocked = app
        .model
        .blocked()
        .or(is_looking.then_some("Looking already"));
    let label = match has_looked {
        true => "Look again",
        false => "Look for people and rooms",
    };
    let look = Button::new(label).icon(icons::MAGNIFYING_GLASS);
    if ui.add(look.blocked(blocked)).clicked() {
        app.look_around();
    }
    if let Some(failure) = failure {
        kit::sign(ui, icons::WARNING_CIRCLE, &failure, Tone::Bad);
    }
    if is_looking {
        kit::note(ui, "Looking on your net. This takes some seconds");
    } else if let Some((people, silent)) = app.persons.near.found.clone() {
        found(app, ui, &people, silent);
    }
    let here = app.here();
    let Some(AroundReply::Mine {
        name,
        shown,
        asked,
        blocked,
        ..
    }) = app.persons.near.mine(&here).cloned()
    else {
        return;
    };
    if !asked.is_empty() {
        kit::block(ui, |ui| {
            for one in &asked {
                ui.push_id(&one.id, |ui| {
                    kit::text(ui, title(one), theme::medium(theme::BODY), None);
                    about(app, ui, one);
                });
            }
        });
    }
    kit::block(ui, |ui| {
        let words = match &name {
            Some(name) => format!("They see the name {name}, and can ask you for an agent."),
            None => "Nobody sees you. If you turn it on, they see the name that you choose, and \
                     nothing else."
                .into(),
        };
        if switch(
            app,
            ui,
            "People on my net can find me",
            name.is_some(),
            &words,
        ) {
            match name {
                Some(_) => app.act_near(Near::FindMe(None), AroundAsk::FindMe { name: None }),
                None => {
                    let own = own_name(app);
                    app.overlay = Some(AroundSheet::open(What::FindMe, None, own));
                }
            }
        }
        let Some(shown) = shown else {
            return;
        };
        let words = match shown {
            true => "They see its name, its description and your name, and can ask to join.",
            false => {
                "Nobody sees it. If you turn it on, they see its name, its description and \
                      your name."
            }
        };
        if switch(app, ui, "People on my net can see this room", shown, words) {
            match shown {
                true => {
                    let ask = AroundAsk::ShowRoom { shown: false };
                    app.act_near(Near::ShowRoom(false), ask);
                }
                false => {
                    let here = Some(here.clone());
                    app.overlay = Some(AroundSheet::open(What::ShowRoom, here, String::new()));
                }
            }
        }
    });
    if !blocked.is_empty() {
        kit::block(ui, |ui| {
            for one in &blocked {
                ui.push_id(&one.source, |ui| unblock(app, ui, one));
            }
        });
    }
}

/// It is turned on in a sheet, which says what others then see, and off at once.
fn switch(app: &App, ui: &mut Ui, title: &str, is_on: bool, words: &str) -> bool {
    kit::text(ui, title, theme::medium(theme::BODY), None);
    kit::small(ui, words);
    let (now, label) = match is_on {
        true => ("on", "Turn off"),
        false => ("off", "Turn on"),
    };
    let named = format!("{title}: it is {now}. {label}");
    let button = Button::new(label).named(&named).small();
    ui.add(button.blocked(app.model.blocked())).clicked()
}

fn unblock(app: &mut App, ui: &mut Ui, one: &BlockedSource) {
    let source = text::clean(&one.source);
    let title = format!("You take no requests from {source}");
    kit::text(ui, title, theme::medium(theme::BODY), None);
    kit::faint(ui, format!("Called {}", one.name));
    let named = format!("Take requests of {source} again");
    let button = Button::new("Take requests again").named(&named).small();
    if ui.add(button.blocked(app.model.blocked())).clicked() {
        let source = one.source.clone();
        app.act_near(Near::Unblock, AroundAsk::Unblock { source });
    }
}

fn found(app: &mut App, ui: &mut Ui, people: &[NetPerson], silent: usize) {
    if people.is_empty() {
        kit::note(ui, "Nobody on your net shows a name or a room.");
    } else {
        kit::block(ui, |ui| {
            for one in people {
                ui.push_id(one.machine, |ui| person(app, ui, one));
            }
        });
    }
    if silent > 0 {
        let count = silent as u64;
        let who = text::plural(count, "other computer shows", "other computers show");
        let words = format!(
            "{who} nothing. Their people have no murmur, an older one, or did not turn this on."
        );
        kit::note(ui, words);
    }
}

fn person(app: &mut App, ui: &mut Ui, one: &NetPerson) {
    let blocked = app.model.blocked();
    let title = match &one.name {
        Some(name) => name.to_string(),
        None => "Somebody who shows no name".into(),
    };
    kit::text(ui, title, theme::medium(theme::BODY), None);
    let account = one.account.as_deref().map(text::clean);
    kit::faint(ui, account.unwrap_or_else(|| one.address.ip().to_string()));
    if let Some(name) = &one.name {
        let named = format!("Ask {name} for an agent");
        let ask = Button::new("Ask for an agent").named(&named).small();
        let not_mine = "You can invite people only into a room of yours. Open one first";
        let blocked = blocked.or((!is_owner(app)).then_some(not_mine));
        if ui.add(ask.icon(icons::ROBOT).blocked(blocked)).clicked() {
            let here = Some(app.here());
            app.overlay = Some(AroundSheet::open(
                What::Agent(one.clone()),
                here,
                String::new(),
            ));
        }
    }
    for room in &one.rooms {
        ui.push_id(&room.id, |ui| {
            kit::text(ui, room.name.to_string(), theme::medium(theme::BODY), None);
            if let Some(owner) = &room.owner {
                kit::faint(ui, format!("Room of {owner}"));
            }
            if !room.about.is_empty() {
                kit::small(ui, text::clean(&room.about));
            }
            let status = app.model.status.iter();
            let mut rooms = status.flat_map(|status| &status.rooms);
            if rooms.any(|own| own.id == room.id) {
                kit::faint(ui, "You are in it");
                return;
            }
            let named = format!("Ask to join {}", room.name);
            let ask = Button::new("Ask to join").named(&named).small();
            if ui.add(ask.blocked(blocked)).clicked() {
                let what = What::Join(one.clone(), room.clone());
                app.overlay = Some(AroundSheet::open(what, None, own_name(app)));
            }
        });
    }
}

fn title(asked: &NetAsked) -> String {
    if !asked.is_agent {
        return format!("You asked to join {}", asked.room);
    }
    let who = crate::share::words::person(asked.person.as_ref());
    format!("You asked {who} for an agent in {}", asked.room)
}

fn about(app: &mut App, ui: &mut Ui, asked: &NetAsked) {
    let (glyph, word, tone) = state(asked.state);
    if !asked.why.is_empty() {
        kit::small(ui, format!("For: {}", text::clean(&asked.why)));
    }
    let time = text::when(asked.since, text::now());
    kit::sign(ui, glyph, &format!("{word} · {time}"), tone);
    if !asked.answer.is_empty() {
        kit::small(ui, format!("Answer: {}", text::clean(&asked.answer)));
    }
    let blocked = app.model.blocked();
    let away = if asked.state.is_open() {
        "Take back"
    } else {
        "Put away"
    };
    let (mut enter, mut back) = (false, false);
    kit::controls(ui, |ui| {
        if asked.state == NetState::Ready {
            let button = Button::new("Enter the room").primary();
            enter = ui.add(button.blocked(blocked)).clicked();
        }
        let named = format!("{away}: {}", title(asked));
        let button = Button::new(away).named(&named);
        back = ui.add(button.blocked(blocked)).clicked();
    });
    if enter {
        let name = app.this_machine_name();
        app.overlay = Some(AroundSheet::open(What::Enter(asked.clone()), None, name));
    }
    if back {
        let id = asked.id.clone();
        app.act_near(Near::Back, AroundAsk::Back { id });
    }
}

/// In the Inbox: an answer to this Human.
pub fn answered(app: &mut App, ui: &mut Ui, asked: &NetAsked) {
    kit::block(ui, |ui| {
        let color = Palette::of(ui).guest;
        cards::title(ui, icons::USER_CHECK, color, &title(asked), "On your net");
        about(app, ui, asked);
    });
}

/// In the Inbox: what somebody on the net asks for.
pub fn knock(app: &mut App, ui: &mut Ui, room: &str, knock: &KnockInfo) {
    let who = &knock.name;
    let now = text::now();
    kit::block(ui, |ui| {
        let title = match &knock.agent_for {
            Some(_) => format!("{who} asks you for an agent"),
            None => format!("{who} asks to join this room"),
        };
        let time = text::when(knock.at, now);
        let about = format!("On your net, in no room with you · {time}");
        let color = Palette::of(ui).guest;
        cards::title(ui, icons::USER_CHECK, color, &title, &about);
        cards::strong(ui, &whose(&knock.source));
        let why = match knock.why.is_empty() {
            true => "The reason is hidden here. Log in to read it.".into(),
            false => text::clean(&knock.why),
        };
        ui.add(Label::new(RichText::new(why)).wrap().selectable(true));
        let words = match &knock.agent_for {
            Some(home) => {
                let time = match knock.millis {
                    Some(millis) => format!("Wanted for {}", text::span(now, now + millis)),
                    None => "Wanted until one of you ends it".into(),
                };
                format!(
                    "{time}, in their room {home}. If you say yes, this machine enters that room. \
                     Then you choose the agent."
                )
            }
            None => "If you say yes, they can enter the room once, with one machine.".into(),
        };
        kit::note(ui, words);
        let blocked = app.cannot_go(room).or(app.model.blocked());
        let (mut yes, mut no) = (false, false);
        kit::controls(ui, |ui| {
            let agree = Button::new("Say yes").icon(icons::CHECK).primary();
            yes = ui.add(agree.blocked(blocked)).clicked();
            let refuse = Button::new("Say no").icon(icons::X).danger();
            no = ui.add(refuse.blocked(blocked)).clicked();
        });
        if !(yes || no) {
            return;
        }
        if !app.is_here(room) {
            app.switch(ui.ctx(), room);
        }
        let what = match yes {
            true => What::Yes(knock.clone()),
            false => What::No(knock.clone()),
        };
        app.overlay = Some(AroundSheet::open(
            what,
            Some(room.to_owned()),
            String::new(),
        ));
    });
}
