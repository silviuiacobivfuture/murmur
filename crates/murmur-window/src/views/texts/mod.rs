//! One editor for the text of all agents, of a room, and of one agent. Where there is
//! room, what helps stands beside the text. In a narrow window it is behind tabs.

mod claude;
mod counts;
mod proposals;
mod propose;
mod text_part;
mod versions;

use eframe::egui::{Align, Label, Layout, Rect, RichText, Ui, UiBuilder, pos2};
use murmur_core::Label as Name;
use murmur_proto::{Author, ContextAsk, ContextOf, ContextProposal, InboxItem};

use super::{cards, signs::Sign};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Entry, icon_button},
    overlays::{Overlay, ask_first::AskFirst, failure_lines},
    people, text,
    texts::{Doc, Tab, Telling},
    theme::{self, Tone},
    top,
};

const GAP: f32 = 32.0;

/// A proposal among what waits. The texts themselves have more room elsewhere.
pub fn card(app: &mut App, ui: &mut Ui, entry: &InboxItem, proposal: &ContextProposal) {
    let title = top::title(app, entry);
    kit::block(ui, |ui| {
        let (glyph, tone) = Sign::Text.look();
        let color = theme::Palette::of(ui).tone(tone);
        cards::title(ui, glyph, color, &title, "");
        let why = text::one_line(&proposal.why, 200);
        if !why.is_empty() {
            kit::note(ui, format!("Why: {why}"));
        }
        let look = Button::new("Look at it").blocked(app.cannot_go(&entry.room));
        if ui.add(look).clicked() {
            if !app.is_here(&entry.room) {
                app.switch(ui.ctx(), &entry.room);
            }
            app.open_proposal(proposal);
        }
    });
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let of = app.texts.of.clone();
    if let ContextOf::Agent(who) = &of
        && app.model.agent(who).is_none()
    {
        head(app, ui);
        let help = "Its text is kept. It appears here again once it is back.";
        return kit::empty(ui, icons::ROBOT, "This agent is not enabled now", help);
    }
    app.tend_text();
    head(app, ui);
    let doc = doc(app);
    let Some(info) = &doc.info else {
        match doc.failure.clone() {
            Some(failure) => failure_lines(ui, &failure),
            None => kit::loading(ui, "Reading the text"),
        }
        return;
    };
    if !info.may_write {
        return match of {
            ContextOf::Agent(who) => propose::show(app, ui, &who),
            ContextOf::Global | ContextOf::Room => foreign_room(app, ui),
        };
    }
    let asked = app.texts.to_decide(&of).len();
    let proposals = format!("Proposals {asked}");
    let mut tabs = vec![
        (Tab::Text, "Text"),
        (Tab::Claude, "Claude helps"),
        (Tab::Counts, "What counts"),
        (Tab::Versions, "Versions"),
    ];
    if asked > 0 {
        tabs.push((Tab::Proposals, &proposals));
    }
    let is_wide = !theme::is_narrow(ui.ctx());
    let mut tab = self::doc(app).tab;
    if is_wide {
        tabs.remove(0);
    }
    if !tabs.iter().any(|(one, _)| *one == tab) {
        tab = if is_wide { Tab::Claude } else { Tab::Text };
    }
    if !is_wide {
        choose(app, ui, &tabs, tab);
        return part(app, ui, tab);
    }
    let all = ui.available_rect_before_wrap();
    let middle = all.left() + (all.width() - GAP) * 0.525;
    let left = Rect::from_min_max(all.min, pos2(middle, all.bottom()));
    let right = Rect::from_min_max(pos2(middle + GAP, all.top()), all.max);
    ui.scope_builder(UiBuilder::new().id_salt("text").max_rect(left), |ui| {
        text_part::show(app, ui);
    });
    ui.scope_builder(UiBuilder::new().id_salt("side").max_rect(right), |ui| {
        choose(app, ui, &tabs, tab);
        part(app, ui, tab);
    });
}

fn choose(app: &mut App, ui: &mut Ui, tabs: &[(Tab, &str)], tab: Tab) {
    let chosen = eframe::egui::ScrollArea::horizontal()
        .id_salt("text tabs")
        .scroll_bar_visibility(eframe::egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, true])
        .show(ui, |ui| kit::segmented(ui, tabs, Some(tab)))
        .inner;
    if let Some(chosen) = chosen {
        let doc = doc(app);
        (doc.tab, doc.version) = (chosen, None);
        app.read_whole();
    }
}

fn part(app: &mut App, ui: &mut Ui, tab: Tab) {
    match tab {
        Tab::Text => text_part::show(app, ui),
        Tab::Claude => scroll(ui, |ui| claude::show(app, ui)),
        Tab::Counts => scroll(ui, |ui| counts::show(app, ui)),
        Tab::Versions => scroll(ui, |ui| versions::show(app, ui)),
        Tab::Proposals => scroll(ui, |ui| proposals::show(app, ui)),
    }
}

fn scroll(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    kit::column(ui, "text part", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        contents(ui);
    });
}

pub(super) fn doc(app: &mut App) -> &mut Doc {
    let room = app.here();
    app.texts.doc(&room)
}

/// What the text is called.
pub(super) fn title(app: &App, of: &ContextOf) -> String {
    match of {
        ContextOf::Global => "Text for all agents".into(),
        ContextOf::Room => {
            let status = app.model.status.as_ref();
            let room = status.and_then(|status| status.room.as_ref());
            format!("Text for {}", room.map_or("this room", Name::as_str))
        }
        ContextOf::Agent(who) => format!("Text for {}", app.model.title(who)),
    }
}

/// Who wrote something, and where.
pub(super) fn writer(by: &Author, machine: Option<&Name>) -> String {
    let machine = machine.map_or("a machine that left", Name::as_str);
    match by {
        Author::Human => "You".into(),
        Author::Somebody => format!("Somebody on {machine}"),
        Author::Agent(agent) => format!("{agent}@{machine}"),
    }
}

/// A text that is only read, word for word.
pub(super) fn plain(ui: &mut Ui, words: &str) {
    let words = RichText::new(text::clean(words)).font(theme::regular(theme::BODY));
    ui.add(Label::new(words).wrap().selectable(true));
}

/// Something that the Human should see, with its picture.
pub(super) fn sign(ui: &mut Ui, glyph: &str, tone: Tone, words: &str, is_small: bool) {
    let font = match is_small {
        true => theme::regular(theme::SMALL),
        false => theme::medium(theme::BODY),
    };
    let color = match is_small {
        true => theme::Palette::of(ui).tone(tone),
        false => theme::Palette::of(ui).text,
    };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        kit::icon(ui, glyph, theme::ICON, tone);
        ui.add(Label::new(RichText::new(words).font(font).color(color)).wrap());
    });
}

/// What the menu of a text does.
#[derive(Clone, Copy)]
enum Does {
    Share,
    Undo,
    Remove,
}

fn head(app: &mut App, ui: &mut Ui) {
    let of = app.texts.of.clone();
    let title = title(app, &of);
    let is_small = theme::is_small(ui);
    kit::controls(ui, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back").clicked() {
            app.go_back();
        }
        kit::right(ui, |ui| {
            menu(app, ui, &of, &title);
            let mark = mark(self::doc(app));
            let title_only = |ui: &mut Ui| {
                kit::text(ui, &title, theme::bold(theme::PAGE), None).on_hover_text(&title);
            };
            if let Some((glyph, words, tone)) = mark.filter(|_| !is_small) {
                kit::badge(ui, glyph, words, tone);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| match mark {
                // Below each other, so that long names have room.
                Some((glyph, words, tone)) if is_small => {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        title_only(ui);
                        kit::badge(ui, glyph, words, tone);
                    });
                }
                _ => title_only(ui),
            });
        });
    });
}

/// Whether the shown text is the saved one.
fn mark(doc: &Doc) -> Option<(&'static str, &'static str, Tone)> {
    doc.info.as_ref().filter(|info| info.may_write)?;
    if doc.is_behind() {
        return Some((icons::WARNING, "Changed meanwhile", Tone::Warn));
    }
    if doc.is_unsaved() {
        return Some((icons::PENCIL_SIMPLE, "Not saved", Tone::Warn));
    }
    (!doc.now_id().is_empty()).then_some((icons::CHECK_CIRCLE, "Saved", Tone::Good))
}

fn menu(app: &mut App, ui: &mut Ui, of: &ContextOf, title: &str) {
    let blocked = app.model.blocked();
    let doc = doc(app);
    let Some(info) = doc.info.as_ref().filter(|info| info.may_write) else {
        return;
    };
    let shared = info.shared;
    let mut all = Vec::new();
    if matches!(of, ContextOf::Agent(_)) {
        let (name, about) = match shared {
            true => ("Stop sharing it", "Others then see only what they propose."),
            false => (
                "Let others in the room read it",
                "They can read this text, and not change it.",
            ),
        };
        let entry = Entry {
            glyph: icons::USERS_THREE,
            name,
            about,
            blocked,
        };
        all.push((Does::Share, entry));
    }
    let undo = Entry {
        glyph: icons::ARROW_BEND_UP_LEFT,
        name: "Undo what is not saved",
        about: "The text is then the saved one.",
        blocked: (!doc.is_unsaved()).then_some("Everything is saved"),
    };
    let remove = Entry {
        glyph: icons::TRASH,
        name: "Remove the text",
        about: "It stays in Versions.",
        blocked: blocked.or(doc.now().is_empty().then_some("There is no text")),
    };
    all.extend([(Does::Undo, undo), (Does::Remove, remove)]);
    let (does, entries): (Vec<_>, Vec<_>) = all.into_iter().unzip();
    let name = format!("More for {title}");
    let Some(chosen) = kit::action_menu(ui, "text menu", &name, &entries) else {
        return;
    };
    match (does[chosen], of) {
        (Does::Share, ContextOf::Agent(agent)) => {
            let telling = Telling::Share(app.text_key(), agent.clone(), !shared);
            let ask = ContextAsk::Share {
                agent: agent.clone(),
                shared: !shared,
            };
            app.on_text(telling, ask);
        }
        (Does::Share, _) => {}
        (Does::Undo, _) => app.replace_draft("Your text is gone", |doc| doc.draft = None),
        (Does::Remove, _) => remove_text(app, of, title),
    }
}

fn remove_text(app: &mut App, of: &ContextOf, title: &str) {
    let key = app.text_key();
    let when = app.when_text_counts(of);
    let ask = ContextAsk::Set {
        from: murmur_proto::Sender::User,
        of: of.clone(),
        text: String::new(),
        over: Some(doc(app).now_id().to_owned()),
    };
    app.overlay = Some(Overlay::AskFirst(Box::new(AskFirst {
        rest: Some("the older versions. You can go back to each of them."),
        ..AskFirst::new(
            format!("Remove the t{}?", &title[1..]),
            "Remove it",
            Telling::Save(key, String::new(), when).into(),
            murmur_proto::Request::Context(ask),
        )
    })));
}

/// The text of a room that belongs to somebody else.
fn foreign_room(app: &mut App, ui: &mut Ui) {
    let status = app.model.status.as_ref();
    let shown = status.and_then(|status| people::shown(status));
    let owner = shown.and_then(people::owner);
    let owner = owner.unwrap_or("the owner of the room").to_owned();
    let words = doc(app).now().to_owned();
    scroll(ui, |ui| {
        kit::note(
            ui,
            format!("Only {owner} can change it. Your agents read it before your own texts."),
        );
        match words.is_empty() {
            true => _ = kit::faint(ui, "There is no text yet."),
            false => plain(ui, &words),
        }
    });
}

/// A button that is the one filled one only where the editor is not beside it.
pub(super) fn main_if_narrow<'a>(ui: &Ui, button: Button<'a>) -> Button<'a> {
    match theme::is_narrow(ui.ctx()) {
        true => button.primary(),
        false => button,
    }
}
