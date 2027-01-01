//! The agent of another Human: what they show of its text, and a proposal to them.

use eframe::egui::{Id, Ui};
use murmur_core::Address;
use murmur_proto::{
    ContextAsk, ContextEnd, ContextOf, ContextProposal, ContextWay, MAX_CONTEXT, MAX_CONTEXT_NOTE,
    Sender,
};

use super::{doc, plain, sign};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    people, text,
    texts::{Telling, whole},
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, who: &Address) {
    let found = app.model.agent(who);
    let owner = found.and_then(|(machine, _)| people::other(machine));
    let owner = text::one_line(owner.unwrap_or("its owner"), 64);
    let mine = app.texts.mine(&ContextOf::Agent(who.clone())).cloned();
    let doc = doc(app);
    let shared = doc.info.as_ref().is_some_and(|info| info.shared);
    let now = doc.now().to_owned();
    kit::column(ui, "propose", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        kit::section(
            ui,
            "Their text",
            |_| {},
            |ui| {
                if !shared {
                    let hidden = format!(
                        "{owner} does not show the text of this agent. You can still propose something."
                    );
                    kit::note(ui, hidden);
                } else if now.is_empty() {
                    kit::faint(ui, "There is no text for this agent.");
                } else {
                    plain(ui, &now);
                }
            },
        );
        kit::section(
            ui,
            "Your proposal",
            |_| {},
            |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                match mine {
                    Some(mine) => sent(app, ui, &mine, &owner),
                    None => write(app, ui, who, &owner, &now),
                }
            },
        );
    });
}

fn write(app: &mut App, ui: &mut Ui, who: &Address, owner: &str, now: &str) {
    let blocked = app.model.blocked();
    kit::note(
        ui,
        format!(
            "Only {owner} decides about this agent. They see who asks, your reason, and what \
             would change."
        ),
    );
    let wish = &mut doc(app).wish;
    let ways = [(false, "Add something"), (true, "Another text")];
    if let Some(is_whole) = kit::segmented(ui, &ways, Some(wish.is_whole)) {
        // The present text is a good beginning for another one.
        if is_whole && wish.text.trim().is_empty() {
            wish.text = now.to_owned();
        } else if !is_whole && wish.text == now {
            wish.text.clear();
        }
        wish.is_whole = is_whole;
    }
    let (label, rows) = match wish.is_whole {
        true => ("The whole new text", 8),
        false => ("What to add at the end", 4),
    };
    kit::text(ui, label, theme::medium(theme::BODY), None);
    kit::lines_field(ui, Id::unique("text propose"), label, &mut wish.text, rows);
    kit::text(ui, "Why?", theme::medium(theme::BODY), None);
    kit::Area {
        id: Id::unique("text why"),
        hint: "For example: we agreed on this today",
        name: "Why?",
        enabled: true,
        limit: MAX_CONTEXT_NOTE,
        goes_on: false,
    }
    .show(ui, &mut wish.why);
    let (body, why) = (wish.text.trim().to_owned(), wish.why.trim().to_owned());
    if wish.is_whole && !now.is_empty() && !body.is_empty() && body != now {
        kit::diff(ui, now, &body);
    }
    let long = format!("At most {MAX_CONTEXT} characters together");
    let reason = blocked
        .or(body.is_empty().then_some("Write first what you propose"))
        .or(why.is_empty().then_some("Say why you want it"))
        .or((whole(wish, now).chars().count() > MAX_CONTEXT).then_some(long.as_str()));
    let way = match wish.is_whole {
        true => ContextWay::Replace,
        false => ContextWay::Add,
    };
    let label = format!("Send it to {owner}");
    if ui
        .add(Button::new(&label).primary().blocked(reason))
        .clicked()
    {
        let ask = ContextAsk::Propose {
            from: Sender::User,
            of: ContextOf::Agent(who.clone()),
            way,
            text: body,
            why,
        };
        app.on_text(Telling::Propose(app.text_key(), owner.to_owned()), ask);
    }
}

/// What became of the proposal.
fn sent(app: &mut App, ui: &mut Ui, one: &ContextProposal, owner: &str) {
    let answer = one.answer.as_ref();
    let (glyph, tone, words) = match answer.map(|answer| answer.how) {
        Some(ContextEnd::Accepted) => (
            icons::CHECK_CIRCLE,
            Tone::Good,
            format!("{owner} accepted it"),
        ),
        Some(ContextEnd::Changed) => (
            icons::CHECK_CIRCLE,
            Tone::Good,
            format!("{owner} accepted it with changes"),
        ),
        Some(ContextEnd::Refused) => (icons::X_CIRCLE, Tone::Plain, format!("{owner} said no")),
        _ => (icons::HOURGLASS, Tone::Plain, format!("Waits for {owner}")),
    };
    sign(ui, glyph, tone, &words, false);
    if let Some(answer) = answer.filter(|answer| !answer.note.is_empty()) {
        plain(ui, &answer.note);
    }
    let when = text::when(one.at, text::now());
    kit::details(ui, format!("You proposed it {when}"));
    kit::details(
        ui,
        match one.way {
            ContextWay::Add => "To add at the end",
            ContextWay::Replace => "The whole new text",
        },
    );
    plain(ui, &one.text);
    if !one.why.is_empty() {
        kit::details(ui, "Why");
        plain(ui, &one.why);
    }
    let id = one.id;
    let (word, ask) = match answer {
        Some(_) => ("Put it away", ContextAsk::Seen { id }),
        None => ("Take it back", ContextAsk::Withdraw { id }),
    };
    let blocked = app.model.blocked();
    if ui.add(Button::new(word).blocked(blocked)).clicked() {
        app.on_text(Telling::Away(app.text_key()), ask);
    }
}
