//! Everybody in the room, as part of its page: what each may do here, and until when.

use eframe::egui::{Align, Label as Words, Layout, RichText, Ui};
use murmur_core::Label;
use murmur_proto::{HumanInfo, InvitationInfo, Request, ShareInfo, Status};

use super::{guests, shared::owner, wishes};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    looks::Whose,
    overlays::{Overlay, confirm::Confirm, invite::Invite, name::Name, pin, wish::WishSheet},
    people,
    share::words,
    text,
    theme::{self, Palette, Tone},
};

/// Said while they are not shown: how many they are, and who has access to what is here.
pub fn in_short(app: &App, status: &Status) -> String {
    let count = match status.humans.len() {
        0 | 1 => "Only you".into(),
        count => text::plural(count as u64, "person", "people"),
    };
    let given = app.shares.given(&app.here()).into_iter();
    let given = given.map(|share| {
        let name = words::person(share.human.as_ref());
        format!("{name} {}", words::may(share.level))
    });
    let all: Vec<_> = std::iter::once(count).chain(given).collect();
    all.join(" · ")
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    // Not a main button: a value of the room that is edited below has one.
    let share = Button::new("Share this room").icon(icons::USER_CHECK);
    let share = share.blocked(app.model.blocked());
    if ui.add(share).clicked() {
        app.open_give(None);
    }
    kit::note(
        ui,
        "Somebody else can then see your agents here, or use them, for a time that you choose.",
    );
    ui.add_space(4.0);
    kit::block(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        everybody(app, ui, status);
    });
    wishes::list(app, ui);
    let here = app.here();
    for one in app.shares.all_borrowed() {
        if one.room == here {
            guests::gave(app, ui, &one);
        }
    }
    for human in status.humans.iter().filter(|human| !human.is_you) {
        if let Some(name) = &human.name {
            guests::did(app, ui, name);
        }
    }
    ui.add_space(4.0);
    kit::block(ui, |ui| invite(app, ui, status));
}

fn everybody(app: &mut App, ui: &mut Ui, status: &Status) {
    let own = status.humans.iter().find(|human| human.is_you);
    let is_owner = own.is_none_or(|own| own.is_owner);
    for (index, human) in status.humans.iter().enumerate() {
        ui.push_id(("human", index), |ui| one(app, ui, human, is_owner));
    }
    for (index, invitation) in status.invitations.iter().enumerate() {
        ui.push_id(("invitation", index), |ui| open(app, ui, invitation));
    }
}

fn invite(app: &mut App, ui: &mut Ui, status: &Status) {
    let own = status.humans.iter().find(|human| human.is_you);
    let is_owner = own.is_none_or(|own| own.is_owner);
    let offline = app.model.blocked();
    if is_owner {
        let invite = Button::new("Invite somebody").icon(icons::USER_PLUS);
        if ui.add(invite.blocked(offline)).clicked() {
            invite_somebody(app);
        }
        kit::note(
            ui,
            "They take part with their own machines and agents and decide about those \
             themselves. To add a machine of your own, run `murmur setup` on it.",
        );
        return;
    }
    // Otherwise an agent that runs commands could invite a machine as the Human.
    let no_pin = (!status.pin_set).then_some("Set a PIN first");
    let invite = Button::new("Invite another machine of yours").icon(icons::USER_PLUS);
    if ui.add(invite.blocked(offline.or(no_pin))).clicked() {
        pin::before(app, Overlay::Invite(Invite::machine()));
    }
    kit::note(
        ui,
        "Your machines in this room follow you alone. Inviting one needs your PIN, so that no \
         agent can do it in your name.",
    );
}

/// The name of this Human, if they have one.
pub fn own_name(app: &App) -> Option<Label> {
    let status = app.model.status.as_ref();
    let own = status.and_then(|status| status.humans.iter().find(|human| human.is_you));
    own.and_then(|own| own.name.clone())
}

/// Another Human, into the shown room.
pub fn invite_somebody(app: &mut App) {
    let name = own_name(app);
    pin::before(app, Overlay::Invite(Invite::human(name)));
}

/// Away if none of their machines is there.
pub fn is_there(app: &App, human: &HumanInfo) -> bool {
    let status = app.model.status.iter();
    let mut machines = status.flat_map(|status| &status.machines);
    machines.any(|one| one.online && human.machines.contains(&one.name))
}

/// What somebody may do here, and until when.
fn may(app: &App, human: &HumanInfo, share: Option<&ShareInfo>) -> String {
    if human.is_you {
        return if human.is_owner { "Owner" } else { "Invited" }.into();
    }
    let there = match is_there(app, human) {
        true => "Online",
        false => "Offline",
    };
    let Some(share) = share else {
        return format!("{there}. Own agents only");
    };
    let time = match share.until {
        Some(until) => format!("until {}, {}", words::end(until), words::time_of(share)),
        None => words::time_of(share),
    };
    let machines: Vec<_> = share.machines.iter().map(Label::as_str).collect();
    let level = share.level.name();
    format!("{there}. {level}, {time}. On {}", machines.join(", "))
}

fn one(app: &mut App, ui: &mut Ui, human: &HumanInfo, is_owner: bool) {
    let share = human.name.as_ref().filter(|_| !human.is_you);
    let share = share.and_then(|name| app.shares.given_to(&app.here(), name));
    let share = share.cloned();
    let is_small = theme::is_small(ui);
    let about = |app: &App, ui: &mut Ui| {
        ui.horizontal_top(|ui| {
            match share {
                Some(_) => kit::who_icon(ui, Whose::Shared, theme::ICON_LIST),
                None => kit::icon(ui, icons::USER, theme::ICON_LIST, Tone::Plain),
            };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal_wrapped(|ui| {
                    kit::text(ui, people::called(human), theme::medium(theme::BODY), None);
                    if human.is_owner && !human.is_you {
                        kit::faint(ui, "owner");
                    }
                    let machines: Vec<_> = human.machines.iter().map(Label::as_str).collect();
                    kit::faint(ui, text::one_line(&machines.join(", "), 200));
                });
                let p = Palette::of(ui);
                let color = if share.is_some() { p.shared } else { p.soft };
                let words = RichText::new(may(app, human, share.as_ref()));
                let words = words.font(theme::regular(theme::SMALL)).color(color);
                ui.add(Words::new(words).wrap());
            });
        });
    };
    if is_small {
        about(app, ui);
        kit::indented(ui, theme::ICON_LIST + 8.0, |ui| {
            ui.horizontal_wrapped(|ui| acts(app, ui, human, share.as_ref(), is_owner));
        });
        return;
    }
    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
        acts(app, ui, human, share.as_ref(), is_owner);
        ui.with_layout(Layout::top_down(Align::Min), |ui| about(app, ui));
    });
}

/// What can be done about somebody.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    Name,
    Write,
    Ask,
    Access,
    End,
    Remove,
}

fn acts(app: &mut App, ui: &mut Ui, human: &HumanInfo, share: Option<&ShareInfo>, is_owner: bool) {
    let has_name = human.name.is_some();
    let all = [
        (Act::Name, human.is_you),
        (Act::Write, !human.is_you && has_name),
        (Act::Ask, !human.is_you && has_name),
        (Act::Access, !human.is_you && has_name),
        (Act::End, share.is_some()),
        (Act::Remove, !human.is_you && has_name && is_owner),
    ];
    let mut all: Vec<_> = all.iter().filter(|(_, is_there)| *is_there).collect();
    // At the right end, the first one is the outermost.
    if ui.layout().prefer_right_to_left() {
        all.reverse();
    }
    for (act, _) in all {
        one_act(app, ui, human, share, *act);
    }
}

fn one_act(app: &mut App, ui: &mut Ui, human: &HumanInfo, share: Option<&ShareInfo>, act: Act) {
    let blocked = app.model.blocked();
    if act == Act::Name {
        let label = match human.name {
            Some(_) => "Change your name",
            None => "Choose your name",
        };
        let rename = Button::new(label).icon(icons::PENCIL_SIMPLE).small();
        if ui.add(rename.blocked(blocked)).clicked() {
            app.overlay = Some(Overlay::Name(Name::new(human.name.as_ref())));
        }
        return;
    }
    let Some(name) = &human.name else { return };
    match act {
        Act::Name => {}
        Act::Write => {
            let label = format!("Write to {name}");
            let write = Button::new("Write").named(&label).icon(icons::CHAT_TEXT);
            if ui.add(write.small()).clicked() {
                app.open_person(name.clone());
            }
        }
        Act::Ask => {
            let label = format!("Ask {name} for an agent");
            let ask = Button::new("Ask for an agent").named(&label);
            if ui
                .add(ask.icon(icons::ROBOT).small().blocked(blocked))
                .clicked()
            {
                app.overlay = Some(WishSheet::ask(name));
            }
        }
        Act::Access => {
            let (label, long) = match share {
                Some(_) => ("Change", format!("Change the access of {name}")),
                None => ("Give access", format!("Give {name} access")),
            };
            let give = Button::new(label).named(&long).small().blocked(blocked);
            if ui.add(give).clicked() {
                app.open_give(Some(name));
            }
        }
        Act::End => {
            if let Some(share) = share
                && owner::end_button(app, ui, share, "End access")
            {
                let here = app.here();
                owner::ask_end(app, &here, share);
            }
        }
        Act::Remove => {
            let label = format!("Remove {name} from the room");
            let remove = Button::new(&label).icon(icons::TRASH).icon_only();
            let remove = remove.small().tip("Remove from the room").blocked(blocked);
            if ui.add(remove).clicked() {
                app.overlay = Some(Overlay::Confirm(remove_human(name)));
            }
        }
    }
}

fn open(app: &mut App, ui: &mut Ui, invitation: &InvitationInfo) {
    let whom = invited(invitation.human.as_ref());
    kit::controls(ui, |ui| {
        kit::icon(ui, icons::CLOCK, theme::ICON_LIST, Tone::Plain);
        kit::right(ui, |ui| {
            let label = format!("Cancel the invitation for {whom}");
            let cancel = Button::new("Cancel").named(&label);
            if ui.add(cancel.blocked(app.model.blocked())).clicked() {
                let human = invitation.human.clone();
                app.act(
                    Action::CancelInvitation(human.clone()),
                    Request::CancelInvitation { human },
                );
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let title = format!("Invitation for {whom}");
                kit::text(ui, title, theme::medium(theme::BODY), None);
                let until = text::exact(invitation.expires);
                kit::faint(ui, format!("not used yet, works until {until}"));
            });
        });
    });
}

/// Whom an invitation is for.
pub fn invited(human: Option<&Label>) -> String {
    human.map_or_else(|| "your other machine".into(), Label::to_string)
}

fn remove_human(name: &Label) -> Confirm {
    Confirm::act(
        format!("Remove {name} from the room?"),
        format!(
            "All machines of {name} leave the room. They keep what they already received, and \
             need a new invitation to come back."
        ),
        "Remove from room",
        Action::RemoveHuman(name.clone()),
        Request::RemoveHuman {
            human: name.clone(),
        },
    )
}
