//! Rules that end, limits, and what a template asks for, as changes that wait.

use murmur_core::Address;
use murmur_proto::{Change, Ends, Level, LimitOf, NamedChange, Tune, WorkLimits};

use super::{Facts, approval};
use crate::{app::App, text, views::limits::NOTE};

pub(super) fn facts(app: &App, room: &str, change: &NamedChange) -> Facts {
    match change {
        Change::Timed {
            of, policy, ends, ..
        } => timed(approval(app, room, of, Some(*policy)), ends),
        Change::FirstLevel { level } => first_level(level),
        Change::StartModel { tune } => start_model(tune),
        Change::Limit { of, limits, .. } => limit(of, limits),
        // Nobody asks for these. murmur and the Human write them at once.
        Change::GoOn { .. } => Facts::new("An agent at its limit", None, "goes on once"),
        _ => Facts::new("A rule that ends by itself", None, "is over"),
    }
}

fn timed(facts: Facts, ends: &Ends) -> Facts {
    let ends = text::clean(&ends.words(text::exact));
    Facts {
        after: format!("{}, {ends}", facts.after),
        ..facts.means("murmur tells you before the end. Then what was set before counts again.")
    }
}

fn first_level(level: &Level) -> Facts {
    Facts::new("How murmur checks new projects", None, level.preset.word())
        .means("It counts for projects that come into the room from now on.")
}

fn start_model(tune: &Tune) -> Facts {
    Facts::new("Model of new agents", None, text::clean(&tune.words()))
        .means("Agents that run now keep their model.")
}

fn limit(of: &LimitOf<Address>, limits: &WorkLimits) -> Facts {
    let after = match limits.lines() {
        none if none.is_empty() => "Nothing is limited.".into(),
        lines => lines.join(". "),
    };
    Facts::new(format!("Limits for {}", of.words()), None, after).means(NOTE)
}
