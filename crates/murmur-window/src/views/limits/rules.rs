//! Approval settings that end by themselves. The page has the same in `limits/rules.js`.

use eframe::egui::{Label, RichText, Ui};
use murmur_core::{Address, Label as Name};
use murmur_proto::{ApprovalOf, Change, EntryId, LimitAsk, NamedRule, RuleNotice, rule_words};

use super::{go, send};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    overlays::{Overlay, timed::Timed},
    text,
    theme::{Palette, Tone},
    views::cards,
};

const THEN: &str = "Then what was set before counts again.";
const AGAIN: &str = "What was set before counts again.";

pub fn title(notice: &RuleNotice) -> &'static str {
    match notice.ended {
        Some(_) => "A rule ended",
        None => "A rule ends soon",
    }
}

/// Such as "ends Sat 2 Jan 2027, 18:30:00".
fn ends(rule: &NamedRule) -> String {
    match rule.at {
        Some(at) => format!("ends {}", text::exact(at)),
        None => text::clean(&rule.ends.words(text::exact)),
    }
}

/// The same with the names that the Human gave.
fn what(app: &App, room: &str, rule: &NamedRule) -> String {
    match &rule.of {
        ApprovalOf::Agent(agent) => rule_words(&rule.of, rule.policy).replacen(
            &agent.to_string(),
            &app.words_in(room, agent),
            1,
        ),
        _ => rule.what(),
    }
}

fn is_sending(app: &App, room: &str, id: EntryId) -> bool {
    app.is_pending_in(
        room,
        |action| matches!(action, Action::Limiting { ask: LimitAsk::Seen { rule }, .. } if *rule == id),
    )
}

pub(super) fn card(app: &mut App, ui: &mut Ui, room: &str, notice: &RuleNotice) {
    let rule = &notice.rule;
    let sending = is_sending(app, room, rule.id).then_some("It is being sent");
    let blocked = app.model.blocked().or(app.cannot_go(room)).or(sending);
    let (mut seen, mut other) = (false, false);
    kit::block(ui, |ui| {
        let when = match notice.ended {
            Some(at) => format!("It ended {}", text::exact(at)),
            None => format!("It {}", ends(rule)),
        };
        let color = Palette::of(ui).tone(Tone::Warn);
        cards::title(ui, icons::CLOCK, color, title(notice), &when);
        ui.add(Label::new(RichText::new(what(app, room, rule))).wrap());
        let (then, yes, no) = match notice.ended {
            Some(_) => (AGAIN, "OK", "Set it again"),
            None => (THEN, "Let it end", "Keep it"),
        };
        kit::note(ui, then);
        kit::controls(ui, |ui| {
            let button = Button::new(yes).icon(icons::CHECK).primary();
            seen = ui.add(button.blocked(blocked)).clicked();
            other = ui.add(Button::new(no).blocked(blocked)).clicked();
        });
    });
    if seen {
        let done = "murmur says no more about this rule".into();
        let ask = LimitAsk::Seen { rule: rule.id };
        send(app, room, ask, done, "The rule was not put away".into());
    }
    if other {
        go(app, ui, room);
        match notice.ended {
            Some(_) => {
                let sheet = Timed::new(rule.of.clone(), rule.policy);
                app.overlay = Some(Overlay::Timed(Box::new(sheet)));
            }
            None => app.propose(Change::Approval {
                of: rule.of.clone(),
                policy: Some(rule.policy),
            }),
        }
    }
}

/// Below an approval setting: what ends by itself there, and the way to set one.
pub fn lines(app: &mut App, ui: &mut Ui, of: &ApprovalOf<Address, Name>) {
    let rules = app.model.settings().map_or(&[][..], |now| &now.timed);
    let rules: Vec<_> = rules
        .iter()
        .filter(|rule| rule.of == *of)
        .cloned()
        .collect();
    for rule in rules {
        ui.horizontal_top(|ui| {
            kit::icon(ui, icons::CLOCK, crate::theme::ICON_SMALL, Tone::Warn);
            kit::note(ui, format!("It {}. {THEN}", ends(&rule)));
        });
    }
    let whom = match of {
        ApprovalOf::Room => "each agent of this room".into(),
        ApprovalOf::Agent(agent) => agent.to_string(),
        ApprovalOf::Machine(machine) => machine.to_string(),
    };
    let fixed = crate::views::room_page::fixed(app);
    let name = format!("Set a rule that ends by itself for {whom}");
    let button = Button::new("Set for a time").icon(icons::CLOCK);
    let button = button.small().named(&name).blocked(fixed.as_deref());
    if ui.add(button).clicked() {
        let sheet = Timed::new(of.clone(), murmur_core::Policy::Auto);
        app.overlay = Some(Overlay::Timed(Box::new(sheet)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../../murmur-web/page/limits/rules.js");
        for words in [
            THEN,
            AGAIN,
            "A rule ended",
            "A rule ends soon",
            "Let it end",
            "Keep it",
            "Set it again",
            "Set for a time",
            "murmur says no more about this rule",
        ] {
            assert!(page.contains(words), "{words}");
        }
    }
}
