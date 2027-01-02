//! What waits in a borrowed room, as the guest sees it: with buttons if they may answer,
//! and with who decides if they may not. Each card says for whom it is.

use std::sync::Arc;

use eframe::egui::{Key, Label, Margin, Rect, RichText, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use murmur_proto::{Ask, Item, Message, Question};

use super::{said, violet_words};
use crate::{
    app::App,
    icons, keys,
    kit::{self, Button, Field},
    share::{self, Borrowed, Entry, To, What, author},
    text,
    theme::{self, Palette},
    views::{approvals, cards, choices, dialogs, signs::Sign, waiting},
};

/// How wide the mark at its edge is, and how far the card is from it.
const EDGE: f32 = 3.0;
const INSIDE: i8 = 14;

/// The keys act on it as a whole once it is marked.
pub fn show(app: &mut App, ui: &mut Ui, one: &Arc<Borrowed>, entry: &Entry<'_>) {
    let item = entry.item;
    let key = (one.key.clone(), Some(item.id));
    let id = keys::card_id(&key);
    let margin = Margin {
        left: INSIDE,
        ..Margin::ZERO
    };
    let drawn = ui.push_id(id, |ui| {
        let frame = eframe::egui::Frame::new().inner_margin(margin);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            let words = format!("For {}, room {}", one.owner(), one.room_name);
            violet_words(ui, &words, theme::SMALL);
            contents(app, ui, one, entry);
            if !one.may_answer_for(&entry.who()) {
                violet_words(ui, &format!("{} decides", one.owner()), theme::SMALL);
            }
        });
    });
    let rect = drawn.response.rect;
    let edge = Rect::from_min_max(rect.min, pos2(rect.left() + EDGE, rect.bottom()));
    ui.painter().rect_filled(edge, 1.0, Palette::of(ui).shared);
    let response = ui.interact(rect, id, Sense::focusable_noninteractive());
    let name = format!(
        "For {}, room {}: {}",
        one.owner(),
        one.room_name,
        share::title(one, entry)
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Group, true, &name));
    kit::marks::note(ui, id, rect, false);
    ui.scope(|ui| {
        ui.set_clip_rect(ui.clip_rect().expand2(vec2(10.0, 0.0)));
        let around = response.clone().with_new_rect(rect.expand(6.0));
        kit::focus_ring(ui, &around, theme::ROUND);
    });
}

fn contents(app: &mut App, ui: &mut Ui, one: &Arc<Borrowed>, entry: &Entry<'_>) {
    let item = entry.item;
    let may = one.may_answer_for(&entry.who());
    let busy = app.guest_busy(&one.key, item.id);
    let busy = busy.as_deref();
    match entry.what {
        What::Dialog(dialog) => {
            let about = |ui: &mut Ui| head(ui, one, entry);
            match &dialog.ask {
                Ask::Questions(questions) if may => {
                    let mut reply = None;
                    dialogs::of_claude(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 12.0;
                        about(ui);
                        reply = choices::show(app, ui, &one.key, item.id, questions, busy);
                    });
                    if let Some(reply) = reply {
                        app.answer_shared(&one.key, item, reply);
                    }
                }
                Ask::Permission(permission) if may => {
                    let reply = kit::block(ui, |ui| {
                        about(ui);
                        dialogs::allow(app, ui, &one.key, item, permission, busy)
                    });
                    if let Some(reply) = reply {
                        app.answer_shared(&one.key, item, reply);
                    }
                }
                ask => kit::block(ui, |ui| {
                    about(ui);
                    read(ui, ask);
                }),
            }
        }
        What::Question(asked) => question(app, ui, one, entry, asked, busy),
        What::Approval(message) => approval(app, ui, one, entry, message, busy),
    }
}

/// Its title, and who and when.
fn head(ui: &mut Ui, one: &Borrowed, entry: &Entry<'_>) {
    let p = Palette::of(ui);
    let time = entry.item.timestamp.millis;
    let (sign, about) = match entry.what {
        What::Dialog(dialog) => match dialog.ask {
            Ask::Permission(_) => (Sign::of_dialog(&dialog.ask), text::when(time, text::now())),
            Ask::Questions(_) => {
                let still = format!("stands still for {}", text::span(time, text::now()));
                (Sign::Claude, still)
            }
        },
        _ => (Sign::Question, text::when(time, text::now())),
    };
    let (glyph, tone) = sign.look();
    cards::title(ui, glyph, p.tone(tone), &share::title(one, entry), &about);
}

/// What Claude asks, for a guest who can only read: without anything to press.
fn read(ui: &mut Ui, ask: &Ask) {
    match ask {
        Ask::Permission(permission) => {
            if permission.is_cut {
                kit::note(ui, "Only a part of it is shown.");
            }
            let shown = text::clean(&permission.detail);
            kit::well(ui, |ui| {
                let shown = match shown.trim() {
                    "" => "(nothing to show)",
                    _ => &shown,
                };
                let shown = RichText::new(shown).monospace();
                ui.add(Label::new(shown).wrap().selectable(true));
            });
        }
        Ask::Questions(questions) => {
            for question in questions {
                let words = RichText::new(text::clean(&question.text));
                let words = words.font(theme::medium(theme::BODY));
                ui.add(Label::new(words).wrap().selectable(true));
                for option in &question.options {
                    kit::small(ui, format!("•  {}", text::one_line(&option.label, 200)));
                }
            }
        }
    }
}

fn question(
    app: &mut App,
    ui: &mut Ui,
    one: &Arc<Borrowed>,
    entry: &Entry<'_>,
    asked: &Question,
    busy: Option<&str>,
) {
    let item = entry.item;
    let key = (one.key.clone(), Some(item.id));
    let to = To::Question(item.id);
    let mut answer = None;
    kit::block(ui, |ui| {
        head(ui, one, entry);
        let words = RichText::new(text::clean(&asked.text));
        ui.add(Label::new(words).wrap().selectable(true));
        waiting::reason(ui, "Why", &asked.why);
        let options = asked.options.iter().map(|one| text::one_line(one, 200));
        let options: Vec<_> = options.collect();
        if !one.may_answer_for(&entry.who()) {
            if !options.is_empty() {
                let words = format!("Answers to choose from: {}", options.join(" · "));
                kit::small(ui, words);
            }
            return;
        }
        let wanted = app.asked.takes_option(&key);
        if !options.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (index, label) in options.iter().enumerate() {
                    let button = ui.add(Button::new(label).blocked(busy));
                    if wanted == Some(index) {
                        button.request_focus();
                    }
                    if button.clicked() {
                        answer = Some((asked.options[index].clone(), false));
                    }
                }
            });
        }
        let mut written = app.shares.text_for(&one.key, &to).to_owned();
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let is_empty = written.trim().is_empty();
                let missing = is_empty.then_some("Write an answer first");
                let button = Button::new("Answer").primary();
                let mut pressed = ui.add(button.blocked(busy.or(missing))).clicked();
                let id = ("shared answer", &one.key, item.id);
                let field = Field::new(id, "Write another answer").show(ui, &mut written);
                if app.asked.takes_field(&key) {
                    field.request_focus();
                }
                if field.changed() {
                    let label = || {
                        let who = entry.who();
                        let asked = text::one_line(&asked.text, 120);
                        format!("Answer to {} on {}: {asked}", who.agent, who.machine)
                    };
                    app.shares.write(&one.key, &to, written.clone(), label);
                }
                pressed |= field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                if pressed && !is_empty && busy.is_none() {
                    answer = Some((written.trim().to_owned(), true));
                }
            });
        });
    });
    if let Some((text, is_typed)) = answer {
        app.reply_shared(&one.key, item, entry.who(), (&text, is_typed));
    }
}

fn approval(
    app: &mut App,
    ui: &mut Ui,
    one: &Arc<Borrowed>,
    entry: &Entry<'_>,
    message: &Message,
    busy: Option<&str>,
) {
    let item: &Item = entry.item;
    let key = (one.key.clone(), Some(item.id));
    let from = said::writer(app, one, item, author(item, message).as_ref());
    let mut answer = None;
    kit::block(ui, |ui| {
        let time = text::when(item.timestamp.millis, text::now());
        let about = format!("From {from} · {time}");
        let title = share::title(one, entry);
        let (glyph, tone) = Sign::Message.look();
        let color = Palette::of(ui).tone(tone);
        cards::title(ui, glyph, color, &title, &about);
        approvals::said(app, ui, &key, message);
        said::files(app, ui, one, message);
        waiting::context(ui, item);
        if !one.may_answer_for(&entry.who()) {
            return;
        }
        let wanted = app.asked.takes_button(&key).filter(|_| busy.is_none());
        // Who cannot write to an agent cannot allow their own message to it either.
        let only_owner = !one.may_write_to(&entry.who()) && said::is_own(app, item);
        kit::controls(ui, |ui| {
            let allow = (!only_owner).then(|| {
                let allow = Button::new("Allow").icon(icons::CHECK).primary();
                ui.add(allow.blocked(busy))
            });
            let deny = Button::new("Deny").icon(icons::X).danger();
            let deny = ui.add(deny.blocked(busy));
            if let Some(wanted) = wanted {
                let button = if wanted { allow.as_ref() } else { Some(&deny) };
                button.into_iter().for_each(|button| button.request_focus());
            }
            let is_allowed = allow.is_some_and(|allow| allow.clicked());
            if is_allowed || deny.clicked() {
                answer = Some(is_allowed);
            }
        });
        if only_owner {
            let words = format!(
                "You or your agent wrote this message, so only {} can allow it.",
                one.owner()
            );
            kit::note(ui, words);
            return;
        }
        kit::note(
            ui,
            format!(
                "If you allow it, {} gets it and works on it on {}.",
                message.to, entry.machine
            ),
        );
    });
    if let Some(allow) = answer {
        app.decide_shared(&one.key, item, (message.to.clone(), from), allow);
    }
}
