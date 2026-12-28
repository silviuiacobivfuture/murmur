//! On a machine without any fonts, every sign of the window can be drawn, and
//! no text from outside can stop it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::{collections::BTreeSet, path::Path};

use eframe::egui::{FontFamily, FontId, Key, MissingGlyphPolicy};
use murmur_proto::{Actor, Event};
use support::{
    State, data,
    herdr::{LARGE, open, state},
    stage::Stage,
    work,
};

/// Emoji with joiners and flags, Chinese, Arabic, Devanagari, lines of a
/// terminal, letters with many marks, signs nobody has, and none at all.
const STRANGE: &str = "👩‍👩‍👧 🇪🇺 你好世界 مرحبا नमस्ते ┌─┬─┐ ▓▒░ a\u{301}\u{302}\u{303} \
                       \u{10ffff}\u{e000}\u{fdd0}\u{378} \u{200b}\u{feff}";

fn signs(folder: &Path, all: &mut BTreeSet<char>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            signs(&path, all);
        } else {
            let code = std::fs::read_to_string(&path).unwrap();
            all.extend(code.chars().filter(|sign| !sign.is_ascii()));
        }
    }
}

fn has_all(stage: &Stage) {
    let mut all = BTreeSet::new();
    signs(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
    assert!(all.contains(&'❯') && all.len() > 20);
    // What `overlays::help` writes with a number.
    all.insert('\u{a0}');
    let named = |name: &str| FontFamily::Name(name.into());
    for family in [
        FontFamily::Proportional,
        FontFamily::Monospace,
        named("medium"),
        named("bold"),
    ] {
        let font = FontId::new(14.0, family.clone());
        let has = |sign: &&char| {
            let ctx = &stage.window.ctx;
            !ctx.fonts_mut(|fonts| fonts.has_glyph(&font, **sign))
        };
        let missing: Vec<_> = all.iter().filter(has).collect();
        assert!(missing.is_empty(), "{family:?} lacks {missing:?}");
    }
}

#[test]
fn every_sign_of_the_code_is_in_the_fonts_that_come_along() {
    has_all(&Stage::new(Some(data::busy()), LARGE));
    has_all(&open(Some(state()), LARGE, "dark", |builder| builder));
}

fn strange(mut state: State) -> State {
    for machine in &mut state.status.machines {
        for agent in &mut machine.agents {
            agent.title = format!("{} {STRANGE}", agent.title);
            agent.activity = STRANGE.into();
        }
    }
    let approvals = state.status.approvals.iter_mut();
    for item in approvals.chain(&mut state.history) {
        match &mut item.event {
            Event::Message(message) => {
                message.text = STRANGE.into();
                for file in &mut message.attachments {
                    file.name = format!("{STRANGE}.txt");
                }
            }
            Event::Question(question) => question.text = STRANGE.into(),
            _ => {}
        }
    }
    let line = work::said(Actor::Agent, "", STRANGE);
    work::more(&mut state.work, vec![line]);
    state
}

#[test]
fn a_strange_text_is_drawn_in_every_view() {
    let mut state = strange(data::busy());
    state.work = strange(support::herdr::state()).work;
    // As in the real window, which `window::run` tells so.
    let mut stage = Stage::build(Some(state), LARGE, |builder| builder.allow_missing_glyphs());
    assert_eq!(
        stage.window.ctx.missing_glyph_policy(),
        MissingGlyphPolicy::Tofu
    );
    assert!(stage.shows("你好世界"));
    for view in [
        "Agents",
        "Messages",
        "Teams",
        "Clipboard",
        "Transfers",
        "Settings",
    ] {
        stage.view(view);
        assert!(stage.shows(view), "{view}");
    }
    stage.ctrl(Key::K);
    stage.write(STRANGE);
    stage.key(Key::Escape);
    stage.ctrl(Key::Num1);
    assert!(stage.shows("你好世界"));
}

#[test]
fn a_strange_text_is_drawn_in_the_herdr_layout() {
    let state = strange(state());
    let mut stage = open(Some(state), LARGE, "dark", |builder| {
        builder.allow_missing_glyphs()
    });
    assert!(stage.shows("你好世界"));
    stage.write(STRANGE);
    assert!(stage.holds("你好世界") || stage.shows("你好世界"));
    stage.after(Key::G);
    assert!(stage.shows("你好世界"));
}
