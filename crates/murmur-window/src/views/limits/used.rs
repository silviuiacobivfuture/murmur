//! What agents, tasks and projects used. murmur has no prices of its own: an amount is what
//! Claude Code estimates, and it always says so. The page has the same in `limits/used.js`.

use std::time::Duration;

use eframe::egui::Ui;
use murmur_core::Address;
use murmur_proto::{
    ContextUse, Failure, LimitAsk, MONEY_NOTE, NO_MONEY, Request, Spending, USED_SOURCE, Used,
};

use crate::{
    app::App,
    board::Asked,
    kit::{self, Button},
    overlays, text, theme,
    views::fields::setting,
};

/// How often it is asked for while it is shown, in milliseconds.
const EVERY: u64 = 60_000;

/// What was known last, and why it is not known now.
#[derive(Default)]
pub struct Known {
    at: u64,
    pub found: Option<Used>,
    pub failure: Option<Failure>,
}

fn load(app: &mut App, ui: &Ui) {
    let now = text::now();
    let is_asked = app.board.is_asked(|asked| matches!(asked, Asked::Used));
    let is_old = now.saturating_sub(app.board.used.at) >= EVERY;
    if !is_asked
        && is_old
        && app.model.is_online()
        && let Some(id) = app.link.ask(Request::Limits(LimitAsk::Used))
    {
        app.board.asked(id, Asked::Used);
        app.board.used.at = now;
    }
    ui.ctx().request_repaint_after(Duration::from_millis(EVERY));
}

fn failed(app: &mut App, ui: &mut Ui) -> bool {
    let Some(failure) = app.board.used.failure.clone() else {
        return false;
    };
    overlays::failure_lines(ui, &failure);
    if ui.add(Button::new("Try again")).clicked() {
        app.board.used.at = 0;
    }
    true
}

fn row(ui: &mut Ui, name: &str, used: &Spending, context: Option<&ContextUse>) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        kit::text(ui, name, theme::medium(theme::BODY), None);
        kit::note(ui, used.words());
        if let Some(context) = context {
            kit::note(ui, format!("Context: {}", context.words()));
        }
        if used.cost.is_some() {
            kit::note(ui, used.cost_words());
        }
    });
    ui.add_space(8.0);
}

fn group<'a>(
    ui: &mut Ui,
    title: &str,
    rows: impl Iterator<Item = (String, &'a Spending, Option<&'a ContextUse>)>,
) {
    let mut rows = rows.peekable();
    if rows.peek().is_none() {
        return;
    }
    kit::section(
        ui,
        title,
        |_| {},
        |ui| {
            for (name, used, context) in rows {
                row(ui, &name, used, context);
            }
        },
    );
}

/// On the page of the room.
pub fn show(app: &mut App, ui: &mut Ui) {
    load(app, ui);
    let has_failed = failed(app, ui);
    let Some(found) = &app.board.used.found else {
        if !has_failed {
            kit::loading(ui, "Asking your machines");
        }
        return;
    };
    kit::block(ui, |ui| {
        row(ui, "This room", &found.room, None);
        if found.room.since > 0 {
            let since = text::exact(found.room.since);
            kit::note(ui, format!("Counted since {since}."));
        }
    });
    let agents = found.agents.iter();
    let agents = agents.map(|one| (one.agent.to_string(), &one.used, one.context.as_ref()));
    let gone = (found.gone.turns > 0).then(|| ("Agents that left".into(), &found.gone, None));
    group(ui, "Agents", agents.chain(gone));
    for (title, all) in [("Projects", &found.projects), ("Tasks", &found.tasks)] {
        let rows = all.iter();
        group(
            ui,
            title,
            rows.map(|(key, used)| (text::one_line(key, 40), used, None)),
        );
    }
    if !found.missing.is_empty() {
        let names: Vec<_> = found.missing.iter().map(ToString::to_string).collect();
        let names = names.join(", ");
        kit::note(ui, format!("The numbers of {names} are missing."));
    }
    kit::note(ui, USED_SOURCE);
    kit::note(
        ui,
        match found.room.cost {
            Some(_) => MONEY_NOTE,
            None => NO_MONEY,
        },
    );
}

/// On the page of an agent.
pub fn of_agent(app: &mut App, ui: &mut Ui, who: &Address) {
    load(app, ui);
    let known = &app.board.used;
    let lines = match (&known.found, &known.failure) {
        (None, None) => ["Asking its machine"; 3].map(str::to_owned),
        (None, Some(_)) => ["Not known now."; 3].map(str::to_owned),
        (Some(found), _) => {
            let one = found.agents.iter().find(|one| one.agent == *who);
            let context = one.and_then(|one| one.context.clone()).unwrap_or_default();
            let used = one.map(|one| one.used.clone()).unwrap_or_default();
            let note = used
                .cost
                .map_or_else(String::new, |_| format!(" {MONEY_NOTE}"));
            [
                context.words(),
                used.words(),
                format!("{}{note}", used.cost_words()),
            ]
        }
    };
    for (name, words) in ["Context", "Tokens", "Cost"].into_iter().zip(lines) {
        setting(ui, name, &words, |_| {});
    }
    kit::note(ui, USED_SOURCE);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../../murmur-web/page/limits/used.js");
        for words in [
            "This room",
            "Agents that left",
            "Counted since ",
            "Asking your machines",
            "Asking its machine",
            "Not known now.",
            "are missing.",
            "Context",
            "Tokens",
            "Cost",
        ] {
            assert!(page.contains(words), "{words}");
        }
    }
}
