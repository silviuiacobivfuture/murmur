//! The name and the policy of an agent of somebody else. Its owner's machine decides
//! whether it changes.

use eframe::egui::{Id, Key, RichText, Ui};
use murmur_core::{Address, NameCheck, NameProblem, Named, Policy};
use murmur_proto::Danger;

use super::{Next, Overlay, focus_once};
use crate::{
    app::App,
    kit::{self, Checked, Refused},
    look,
    share::Borrowed,
    theme::{self, Tone},
    views::shared,
};

enum What {
    Name { typed: String, focused: bool },
    Policy,
}

pub struct GuestEdit {
    key: String,
    who: Address,
    what: What,
}

impl GuestEdit {
    fn of(one: &Borrowed, who: &Address, what: What) -> Overlay {
        Overlay::GuestEdit(Box::new(Self {
            key: one.key.clone(),
            who: who.clone(),
            what,
        }))
    }

    pub fn name(one: &Borrowed, who: &Address) -> Overlay {
        let typed = who.agent.to_string();
        let focused = false;
        Self::of(one, who, What::Name { typed, focused })
    }

    pub fn policy(one: &Borrowed, who: &Address) -> Overlay {
        Self::of(one, who, What::Policy)
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        // Nothing can be changed there any more.
        let one = app.shares.one(&self.key).cloned();
        let Some(one) = one.filter(|one| one.may_write_to(&self.who) && !one.is_ended()) else {
            return Next::Close;
        };
        match &mut self.what {
            What::Name { typed, focused } => name(app, ui, &one, &self.who, (typed, focused)),
            What::Policy => policies(app, ui, &one, &self.who),
        }
    }
}

fn name(
    app: &mut App,
    ui: &mut Ui,
    one: &Borrowed,
    who: &Address,
    (typed, focused): (&mut String, &mut bool),
) -> Next {
    if super::title(ui, &format!("Rename {who}")) {
        return Next::Close;
    }
    let enter = ui.input(|input| input.key_pressed(Key::Enter));
    let agents = one.agents().into_iter();
    let agents = agents.filter(|(_, other)| other.machine == who.machine);
    let taken: Vec<_> = agents.map(|(agent, _)| agent.name.clone()).collect();
    let check = NameCheck::new(Named::Agent).taken(&taken).now(&who.agent);
    let checked = check.check(typed);
    let refused = checked.as_ref().err();
    let refused = refused
        .filter(|error| !matches!(error.problem, NameProblem::Same | NameProblem::Empty))
        .map(Refused::from);
    let shown = match typed.trim() {
        "" => "NAME",
        typed => typed,
    };
    let help = format!("Others then write to {shown}@{}.", who.machine);
    let field = Checked::new("new name", "New name")
        .help(Some(&help))
        .refused(refused.as_ref())
        .show(ui, typed);
    *focused &= !enter;
    focus_once(focused, &field);
    let reason = checked.as_ref().err().map(ToString::to_string);
    let away = app.not_now(one, Some(&who.machine));
    let blocked = away.or(reason);
    let (pressed, next) = super::parts::buttons(ui, "Rename", blocked.as_deref());
    if (pressed || enter)
        && next == Next::Stay
        && blocked.is_none()
        && let Ok(name) = checked
    {
        shared::rename(app, one, who, name);
        return Next::Close;
    }
    next
}

/// The guest is not told which policy counts now, so none is marked.
fn policies(app: &mut App, ui: &mut Ui, one: &Borrowed, who: &Address) -> Next {
    if super::title(ui, &format!("Messages of other agents to {who}")) {
        return Next::Close;
    }
    let owner = one.owner();
    if one.asks_for(Danger::LooserPolicy) {
        let words =
            format!("If you choose one that asks less than now, {owner} must say yes first.");
        kit::note(ui, words);
    }
    let blocked = app.not_now(one, Some(&who.machine));
    if let Some(why) = &blocked {
        kit::sign(ui, crate::icons::WIFI_SLASH, why, Tone::Warn);
    }
    let mut chosen = None;
    for policy in [Policy::Ask, Policy::Auto, Policy::Inbox, Policy::Block] {
        let seen = look::policy(policy);
        let about = look::explain_policy(policy);
        let about = about.replace("You approve", &format!("{owner} or you approve"));
        let row = kit::Tall {
            id: Id::unique(("guest policy", &*seen.word)),
            name: &seen.word,
            glyph: Some((seen.icon, seen.tone)),
            leads: false,
        };
        let response = kit::tall_row(ui, &row, |ui| {
            ui.label(RichText::new(&*seen.word).font(theme::medium(theme::BODY)));
            kit::small(ui, about);
        });
        if response.clicked() && blocked.is_none() {
            chosen = Some(policy);
        }
    }
    let Some(policy) = chosen else {
        return Next::Stay;
    };
    shared::set_policy(app, one, who, policy);
    Next::Close
}
