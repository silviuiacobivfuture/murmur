//! When agents write and when they test. The Human chooses the phase and the rule. The
//! page has the same words in `pace.js`.

use eframe::egui::{Id, Ui};
use murmur_proto::{
    MAX_AT_ONCE, PaceRule, PaceSet, ProjectInfo, ProjectPace, Request, TaskAsk, WorkPhase,
};

use crate::{
    action::Action,
    app::App,
    board::{Asked, Part},
    icons,
    kit::{self, Button, Edited, Refused, Tall, ValueRow},
    text,
    theme::{self, Tone},
    views::fields::setting,
};

/// How often the load is asked for while it is shown, in milliseconds.
const EVERY: u64 = 60_000;

pub(super) fn glyph(phase: WorkPhase) -> &'static str {
    match phase {
        WorkPhase::Write => icons::PENCIL_SIMPLE,
        WorkPhase::Test => icons::CHECKS,
    }
}

fn pace_of(app: &App, key: &str) -> ProjectPace {
    let now = app.model.settings().and_then(|now| now.pace_of(key));
    now.cloned().unwrap_or_default()
}

/// On the way of the project: the phase, and what goes on.
pub fn line(app: &mut App, ui: &mut Ui, key: &str) {
    let pace = pace_of(app, key);
    if !pace.rule.on {
        return;
    }
    let title = format!("Phase: {}", pace.phase.word());
    let is_pressed = setting(ui, &title, &pace.now(), |ui| {
        let button = Button::new("Change").icon(glyph(pace.phase));
        ui.add(button.named("Change when agents write and test"))
            .clicked()
    });
    if is_pressed {
        app.show_project(key, Part::Checks);
    }
    ui.add_space(super::APART);
}

fn send(app: &mut App, key: &str, set: PaceSet, said: String) {
    let action = Action::Level {
        key: key.to_owned(),
        said,
    };
    let ask = TaskAsk::Pace {
        project: Some(key.to_owned()),
        set: Some(set),
    };
    app.act(action, Request::Task(ask));
}

pub fn show(app: &mut App, ui: &mut Ui, project: &ProjectInfo, blocked: Option<&str>) {
    let key = &project.key;
    let pace = pace_of(app, key);
    kit::section_title(ui, "When agents write and test", |_| {});
    kit::note(
        ui,
        "murmur tells your agents what they may do now. It cannot stop what they run.",
    );
    let about = match pace.rule.on {
        true => "Agents write first. Then a few test what is written.",
        false => "Agents write and test as they like.",
    };
    if setting(ui, "Phases", about, |ui| {
        kit::switch(ui, "Phases", pace.rule.on, blocked)
    }) {
        let set = PaceSet {
            on: Some(!pace.rule.on),
            ..PaceSet::default()
        };
        let word = if pace.rule.on { "off" } else { "on" };
        send(app, key, set, format!("Phases of {key} are {word}"));
    }
    if pace.rule.on {
        phases(app, ui, key, &pace, blocked);
        rule(app, ui, key, pace.rule, blocked);
    }
    load(app, ui);
}

fn phases(app: &mut App, ui: &mut Ui, key: &str, pace: &ProjectPace, blocked: Option<&str>) {
    for phase in [WorkPhase::Write, WorkPhase::Test] {
        let is_now = pace.phase == phase;
        let chosen = if is_now { ", chosen" } else { "" };
        let name = format!("Phase {}{chosen}. {}", phase.word(), phase.about());
        let tone = if is_now { Tone::Accent } else { Tone::Plain };
        let row = Tall {
            id: Id::unique(("phase", key, phase.word())),
            name: &name,
            glyph: Some((glyph(phase), tone)),
            leads: false,
        };
        let mut response = kit::tall_row(ui, &row, |ui| {
            let word = match is_now {
                true => format!("{}, now", phase.word()),
                false => phase.word().to_owned(),
            };
            kit::text(ui, word, theme::medium(theme::BODY), None);
            kit::small(
                ui,
                if is_now {
                    pace.now()
                } else {
                    phase.about().into()
                },
            );
        });
        if let Some(reason) = blocked {
            response = response.on_hover_text(reason);
        }
        if response.clicked() && !is_now && blocked.is_none() {
            let set = PaceSet {
                phase: Some(phase),
                ..PaceSet::default()
            };
            send(app, key, set, format!("Phase of {key}: {}", phase.word()));
        }
    }
}

fn rule(app: &mut App, ui: &mut Ui, key: &str, rule: PaceRule, blocked: Option<&str>) {
    let about = match rule.auto {
        true => "The test phase begins when everything in work is written.",
        false => "Only you change the phase.",
    };
    let name = "murmur changes the phase";
    if setting(ui, name, about, |ui| {
        kit::switch(ui, name, rule.auto, blocked)
    }) {
        let set = PaceSet {
            auto: Some(!rule.auto),
            ..PaceSet::default()
        };
        let who = if rule.auto {
            "You change"
        } else {
            "murmur changes"
        };
        send(app, key, set, format!("{who} the phase of {key}"));
    }
    for (name, now, help, change) in numbers(&rule) {
        let id = format!("pace {key} {name}");
        let value = now.to_string();
        let row = ValueRow {
            about: Some(help),
            blocked,
            ..ValueRow::new(&id, name, &value)
        };
        let said = row.show(ui, |typed| wrong(typed, rule, change));
        if let Some(Edited::Saved(typed)) = said
            && let Ok(count) = typed.trim().parse()
        {
            send(app, key, change(count), format!("{name} in {key}: {count}"));
        }
    }
}

type Number = (&'static str, u8, &'static str, fn(u8) -> PaceSet);

fn numbers(rule: &PaceRule) -> [Number; 4] {
    [
        (
            "Write at once",
            rule.writers,
            "So many agents at most. The next task waits.",
            |count| PaceSet {
                writers: Some(count),
                ..PaceSet::default()
            },
        ),
        (
            "No tests above",
            rule.quiet_above,
            "While more agents than this write, nobody runs tests.",
            |count| PaceSet {
                quiet_above: Some(count),
                ..PaceSet::default()
            },
        ),
        (
            "Test at once",
            rule.testers,
            "So many agents at most in the test phase.",
            |count| PaceSet {
                testers: Some(count),
                ..PaceSet::default()
            },
        ),
        (
            "Processor",
            rule.processor,
            "In percent, for all tests together. Your agents hear it.",
            |count| PaceSet {
                processor: Some(count),
                ..PaceSet::default()
            },
        ),
    ]
}

/// Only what the daemon takes can be saved.
fn wrong(typed: &str, rule: PaceRule, change: fn(u8) -> PaceSet) -> Option<Refused> {
    let what = match typed.trim().parse::<u8>() {
        Ok(count) => {
            let problem = change(count).on(rule).problem()?;
            let mut letters = problem.chars();
            let first = letters.next().map(|one| one.to_uppercase().to_string());
            format!("{}{}", first.unwrap_or_default(), letters.as_str())
        }
        Err(_) => format!("Write a number. The most is {MAX_AT_ONCE} agents or 100 percent"),
    };
    Some(Refused {
        what,
        why: String::new(),
        instead: None,
    })
}

/// How busy this machine is, with everything that runs on it.
fn load(app: &mut App, ui: &mut Ui) {
    let now = text::now();
    let is_asked = app.board.is_asked(|asked| matches!(asked, Asked::Load));
    if !is_asked && app.model.is_online() && now.saturating_sub(app.board.load.0) >= EVERY {
        let ask = TaskAsk::Pace {
            project: None,
            set: None,
        };
        if let Some(id) = app.link.ask(Request::Task(ask)) {
            app.board.asked(id, Asked::Load);
            app.board.load.0 = now;
        }
    }
    if let Some(load) = app.board.load.1 {
        let percent = load / 10;
        kit::small(
            ui,
            format!("The processor of this machine was {percent} percent busy in the last minute."),
        );
        let next = std::time::Duration::from_millis(EVERY);
        ui.ctx().request_repaint_after(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_refused_before_it_is_sent() {
        let rule = PaceRule::default();
        let [writers, .., processor] = numbers(&rule);
        for (typed, is_wrong) in [("5", false), ("0", true), ("51", true), ("x", true)] {
            assert_eq!(wrong(typed, rule, writers.3).is_some(), is_wrong, "{typed}");
        }
        assert!(wrong("100", rule, processor.3).is_none());
        assert!(wrong("101", rule, processor.3).is_some());
    }

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../../murmur-web/page/flow/pace.js");
        let has = |words: &str| assert!(page.contains(words), "{words}");
        for phase in [WorkPhase::Write, WorkPhase::Test] {
            has(phase.word());
            has(phase.about());
        }
        for (name, _, help, _) in numbers(&PaceRule::default()) {
            has(name);
            has(help);
        }
        has("murmur tells your agents what they may do now. It cannot stop what they run.");
    }
}
