//! The chat with the router, the one agent that is in no room: what was written, which
//! agent got each message and why, and a way to send it to another one.

use std::sync::Arc;

use eframe::egui::{
    Frame, Id, Key, KeyboardShortcut, Margin, Modifiers, RichText, Role, ScrollArea, TextEdit, Ui,
    WidgetInfo,
};
use murmur_core::{Address, Recipient};
use murmur_proto::{Event, Handed, Item, Quick, RouterInfo, RouterState};

use super::{given_cards, painted, pasted};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, icon_button},
    overlays::{self, Overlay, files::FilePicker},
    place::Spot,
    router_talk::{quick, step},
    text,
    theme::{self, Palette, Tone},
    viewer::Goal,
};

/// What a screen says before it is turned on. Starting a Claude uses the plan of the Human.
pub const ABOUT: &str = "The router is a Claude in no room. It knows all your rooms, hands your words \
    on to the right agent, and can ask you back. It starts when you write the first time, and it uses \
    your Claude plan. It cannot approve or change anything.";
const TALLEST: f32 = 180.0;

fn state(info: &RouterInfo) -> (&'static str, &'static str, Tone) {
    match info.state {
        RouterState::Off => (icons::PROHIBIT, "Off", Tone::Plain),
        RouterState::Ready => (icons::CLOCK, "Waits for you", Tone::Plain),
        RouterState::Starting => (icons::CLOCK, "Starting", Tone::Warn),
        RouterState::Here if info.is_busy => (icons::LIGHTNING, "Working", Tone::Good),
        RouterState::Here => (icons::CHECK_CIRCLE, "Ready", Tone::Good),
        RouterState::Away => (icons::WARNING, "Cannot run", Tone::Warn),
    }
}

fn words(info: &RouterInfo) -> &str {
    match info.words.as_str() {
        "" => ABOUT,
        words => words,
    }
}

/// In the list of chats, above all that belongs to a room.
pub fn part(app: &mut App, ui: &mut Ui) {
    let info = app.router_info();
    if !info.is_on() {
        return;
    }
    kit::small(ui, "Router");
    let (glyph, word, tone) = state(&info);
    let row = kit::Tall {
        id: Id::unique("router row"),
        name: &format!("Router, {word}"),
        glyph: None,
        leads: true,
    };
    let response = kit::tall_row(ui, &row, |ui| {
        ui.horizontal_top(|ui| {
            kit::icon(ui, icons::TREE_STRUCTURE, theme::ICON_LIST, Tone::Accent);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::text(ui, "Router", theme::medium(theme::BODY), None);
                ui.horizontal(|ui| {
                    kit::icon(ui, glyph, theme::ICON, tone);
                    kit::small(ui, word);
                });
            });
        });
    });
    if response.on_hover_text(words(&info)).clicked() {
        app.go(View::Router);
    }
    ui.add_space(8.0);
}

pub fn show(app: &mut App, ui: &mut Ui) {
    app.tend_router();
    // Whether the Human wants to see each address first decides who gets the next message.
    let _ = app.loaded.router();
    let info = app.router_info();
    let (glyph, word, tone) = state(&info);
    kit::controls(ui, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back (Esc)").clicked() {
            app.go_back();
        }
        kit::text(ui, "Router", theme::bold(theme::TITLE), None);
        kit::right(ui, |ui| {
            let settings = Button::new("Settings").icon(icons::GEAR).icon_only();
            if ui.add(settings.tip("Turn it on or off")).clicked() {
                app.go(View::Settings);
            }
            if info.state == RouterState::Away {
                let again = Button::new("Start it again").blocked(app.model.blocked());
                if ui.add(again).clicked() {
                    app.turn_router(true);
                }
            }
            kit::badge(ui, glyph, word, tone);
        });
    });
    kit::note(ui, words(&info));
    kit::foot(ui, "composer", |ui| match info.is_on() {
        true => write(app, ui, info.is_here()),
        false => {
            let on = Button::new("Turn on the router").primary();
            if ui.add(on.blocked(app.model.blocked())).clicked() {
                app.turn_router(true);
            }
        }
    });
    messages(app, ui);
}

fn messages(app: &mut App, ui: &mut Ui) {
    let Some(items) = app.router.talk.items.clone() else {
        match app.router.talk.failure.clone() {
            Some(failure) => {
                overlays::failure_lines(ui, &failure);
                if ui.add(Button::new("Try again")).clicked() {
                    app.load_router_talk();
                }
            }
            None => kit::loading(ui, "Loading messages"),
        }
        return;
    };
    if items.is_empty() {
        let help = "Write below what should be done. You need not know which agent does it.";
        return kit::empty(
            ui,
            icons::TREE_STRUCTURE,
            "Nobody wrote to the router yet",
            help,
        );
    }
    ScrollArea::vertical()
        .id_salt("router talk")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.set_max_width((ui.available_width() - 10.0).min(760.0));
            ui.add_space(4.0);
            for item in &items {
                ui.push_id(("router", item.id), |ui| line(app, ui, item));
            }
            ui.add_space(4.0);
        });
}

fn line(app: &mut App, ui: &mut Ui, item: &Arc<Item>) {
    if let Some(one) = step(item) {
        // Only where it is now.
        if app.router.talk.handed(one.message).as_ref() == Some(&one) {
            sent(app, ui, &one);
        }
        return;
    }
    if let Some(one) = quick(item) {
        return went(app, ui, item, &one);
    }
    let (said, files, is_mine) = match &item.event {
        Event::Message(message) => (&message.text, message.attachments.as_slice(), true),
        Event::Answer(answer) => (&answer.text, [].as_slice(), false),
        _ => return,
    };
    words_of(app, ui, item, if is_mine { "You" } else { "Router" }, said);
    for file in files {
        let name = text::one_line(&file.name, 80);
        kit::faint(ui, format!("{name}, {}", text::size(file.size)));
    }
    if is_mine && app.router.talk.handed(item.id).is_none() {
        let own = Button::new("Send it myself").small();
        if ui.add(own.blocked(app.model.blocked())).clicked() {
            app.choose_elsewhere(item.id);
        }
    }
}

fn words_of(app: &mut App, ui: &mut Ui, item: &Item, who: &str, said: &str) {
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.horizontal_wrapped(|ui| {
        kit::text(ui, who, theme::medium(theme::SMALL), None);
        let time = item.timestamp.millis;
        kit::faint(ui, text::when(time, text::now())).on_hover_text(text::exact(time));
    });
    let goes = kit::well(ui, |ui| {
        ui.set_width(ui.available_width());
        painted::show(app, ui, said, "")
    });
    if let Some(goes) = goes {
        painted::go(app, ui, goes);
    }
}

/// What took the quick way. Its room has it, so it cannot go elsewhere from here.
fn went(app: &mut App, ui: &mut Ui, item: &Item, one: &Quick) {
    words_of(app, ui, item, "You", &one.text);
    if one.files > 0 {
        kit::faint(ui, text::plural(one.files as u64, "file", "files"));
    }
    ui.horizontal_wrapped(|ui| {
        kit::icon(ui, icons::ARROWS_LEFT_RIGHT, theme::ICON, Tone::Accent);
        let words = format!("Sent to {} in {} without the router", one.to, one.room_name);
        kit::text(ui, words, theme::medium(theme::SMALL), None);
    });
    kit::small_controls(ui, |ui| {
        let name = format!("Open the chat with {}", one.to);
        if ui.add(Button::new("Open").named(&name).small()).clicked() {
            open(app, ui, (&one.room, &one.to));
        }
    });
}

/// Where a message went, and why.
fn sent(app: &mut App, ui: &mut Ui, one: &Handed) {
    let who = match one.by_human {
        true => "You sent it",
        false => "Sent",
    };
    ui.horizontal_wrapped(|ui| {
        kit::icon(ui, icons::ARROWS_LEFT_RIGHT, theme::ICON, Tone::Accent);
        let words = format!("{who} to {} in {}", one.to, one.room_name);
        kit::text(ui, words, theme::medium(theme::SMALL), None);
    });
    if !one.note.is_empty() {
        kit::note(ui, text::one_line(&one.note, 300));
    }
    kit::small_controls(ui, |ui| {
        let name = format!("Open the chat with {}", one.to);
        if ui.add(Button::new("Open").named(&name).small()).clicked() {
            open(app, ui, (&one.room, &one.to));
        }
        let other = Button::new("Send elsewhere").icon(icons::ARROWS_LEFT_RIGHT);
        let other = other.small().blocked(app.model.blocked());
        if ui.add(other).clicked() {
            app.choose_elsewhere(one.message);
        }
    });
}

fn open(app: &mut App, ui: &Ui, (room, to): (&str, &Address)) {
    let status = app.model.status.as_ref();
    let mut rooms = status.into_iter().flat_map(|status| &status.rooms);
    if !rooms.any(|one| one.id == room) {
        let words = "This machine is not in that room, so its chats are not here";
        app.notices.done(words.into(), None);
        return;
    }
    let spot = Spot {
        room: room.to_owned(),
        view: View::Messages,
        who: Some(Recipient::Agent(to.clone())),
    };
    app.go_to(ui.ctx(), spot);
}

/// The same draft as that of a new message. With no router, murmur finds the agent itself.
fn write(app: &mut App, ui: &mut Ui, is_here: bool) {
    let id = Id::unique("router composer");
    let busy = app.router.is_busy();
    let focused = ui.memory(|memory| memory.has_focus(id));
    let mut send = focused
        && app.overlay.is_none()
        && ui.input_mut(|input| {
            input.modifiers.is_none() && input.consume_key(Modifiers::NONE, Key::Enter)
        });
    let mut draft = std::mem::take(&mut app.router.draft);
    if focused && !busy {
        pasted::take(app, ui, &mut draft);
    }
    let hint = match is_here {
        true => "Write to the router",
        false => "What should be done?",
    };
    let entry = kit::entry(ui, focused).corner_radius(theme::ROUND);
    let entry = entry
        .fill(Palette::of(ui).card)
        .inner_margin(Margin::symmetric(14, 10));
    let mut look = None;
    entry.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ScrollArea::vertical().max_height(TALLEST).show(ui, |ui| {
            let edit = TextEdit::multiline(&mut draft.text)
                .id(id)
                .frame(Frame::NONE)
                .margin(Margin::ZERO)
                .hint_text(RichText::new(hint).color(Palette::of(ui).faint))
                .font(theme::regular(theme::written(ui)))
                .desired_width(f32::INFINITY)
                .desired_rows(2)
                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                .interactive(!busy);
            let response = ui.add(edit);
            response.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, !busy, hint));
            if response.changed() {
                draft.note = None;
            }
        });
        ui.add_enabled_ui(!busy, |ui| {
            look = given_cards::show(&app.given, ui, &mut draft);
        });
    });
    let blocked = match () {
        () if busy => Some("It is on its way"),
        () if draft.is_empty() => Some("Write something or attach a file first"),
        () => app.given.blocked(&draft.files).or(app.model.blocked()),
    };
    if let Some(file) = look {
        let files = draft.files.clone();
        app.view_given(&files, &file, Goal::Unaddressed);
    }
    app.router.draft = draft;
    kit::controls(ui, |ui| {
        let attach = Button::new("Attach files")
            .icon(icons::PAPERCLIP)
            .icon_only();
        if ui
            .add(attach.blocked(busy.then_some("It is on its way")))
            .clicked()
        {
            app.overlay = Some(Overlay::Files(FilePicker::unaddressed(ui.ctx())));
        }
        kit::right(ui, |ui| {
            let button = Button::new("Send").icon(icons::PAPER_PLANE_RIGHT);
            send |= ui
                .add(button.primary().tip("Enter").blocked(blocked))
                .clicked();
            if !theme::is_small(ui) {
                let words = match is_here {
                    true => "It hands your words on as they are",
                    false => "No router runs yet, so murmur finds the agent",
                };
                kit::faint(ui, words);
            }
        });
    });
    if send && blocked.is_none() {
        match app.takes_router() {
            true => app.say_to_router(),
            false => app.route_quickly(),
        }
    }
}
