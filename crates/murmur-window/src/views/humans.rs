//! Everybody in the session, as part of the settings.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::Label;
use murmur_proto::{HumanInfo, InvitationInfo, Request, Status};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    overlays::{Overlay, confirm::Confirm, invite::Invite, name::Name, pin},
    people, text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let own = status.humans.iter().find(|human| human.is_you);
    let is_owner = own.is_none_or(|own| own.is_owner);
    for (index, human) in status.humans.iter().enumerate() {
        ui.push_id(("human", index), |ui| one(app, ui, human, is_owner));
        kit::divider(ui);
    }
    for (index, invitation) in status.invitations.iter().enumerate() {
        ui.push_id(("invitation", index), |ui| open(app, ui, invitation));
        kit::divider(ui);
    }
    let offline = app.model.blocked();
    if is_owner {
        let invite = Button::new("Invite somebody").icon(icons::USER_PLUS);
        if ui.add(invite.blocked(offline)).clicked() {
            let name = own.and_then(|own| own.name.clone());
            pin::before(app, Overlay::Invite(Invite::human(name)));
        }
        kit::note(
            ui,
            "They take part with their own machines and agents and decide about those \
             themselves. To add a machine of your own, run `murmur setup` on it.",
        );
        return;
    }
    // Otherwise an agent that runs commands could invite a machine as the Human.
    let no_pin = (!status.pin_set).then_some("Set a PIN below first");
    let invite = Button::new("Invite another machine of yours").icon(icons::USER_PLUS);
    if ui.add(invite.blocked(offline.or(no_pin))).clicked() {
        pin::before(app, Overlay::Invite(Invite::machine()));
    }
    kit::note(
        ui,
        "Your machines in this session follow you alone. Inviting one needs your PIN, so that no \
         agent can do it in your name.",
    );
}

fn one(app: &mut App, ui: &mut Ui, human: &HumanInfo, is_owner: bool) {
    let blocked = app.model.blocked();
    kit::line(ui, theme::CONTROL, |ui| {
        kit::icon(ui, icons::USER, 18.0, Tone::Plain);
        kit::right(ui, |ui| {
            if human.is_you {
                let label = match human.name {
                    Some(_) => "Change your name",
                    None => "Choose your name",
                };
                let rename = Button::new(label).icon(icons::PENCIL_SIMPLE).small();
                if ui.add(rename.blocked(blocked)).clicked() {
                    app.overlay = Some(Overlay::Name(Name::new(human.name.as_ref())));
                }
            } else if let Some(name) = human.name.as_ref().filter(|_| is_owner) {
                let label = format!("Remove {name} from the session");
                let remove = Button::new("Remove").icon(icons::TRASH).small();
                if ui.add(remove.named(&label).blocked(blocked)).clicked() {
                    app.overlay = Some(Overlay::Confirm(remove_human(name)));
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, people::called(human), theme::medium(theme::BODY), None);
                kit::faint(ui, if human.is_owner { "owner" } else { "invited" });
                let machines: Vec<_> = human.machines.iter().map(Label::as_str).collect();
                kit::faint(ui, text::one_line(&machines.join(", "), 200));
            });
        });
    });
}

fn open(app: &mut App, ui: &mut Ui, invitation: &InvitationInfo) {
    let whom = invited(invitation.human.as_ref());
    kit::line(ui, theme::CONTROL, |ui| {
        kit::icon(ui, icons::CLOCK, 18.0, Tone::Plain);
        kit::right(ui, |ui| {
            let label = format!("Cancel the invitation for {whom}");
            let cancel = Button::new("Cancel").small().named(&label);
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
        format!("Remove {name} from the session?"),
        format!(
            "All machines of {name} leave the session. They keep what they already received, and \
             need a new invitation to come back."
        ),
        "Remove from session",
        Action::RemoveHuman(name.clone()),
        Request::RemoveHuman {
            human: name.clone(),
        },
    )
}
