//! The icons in use, so that one thing always has the same icon.

use eframe::egui::{Context, FullOutput, OutputCommand, Plugin};

pub use egui_phosphor::regular::{
    ARROW_BEND_UP_LEFT, ARROW_DOWN, ARROW_LEFT, ARROW_UP, ARROWS_CLOCKWISE, ARROWS_DOWN_UP,
    ARROWS_LEFT_RIGHT, ASTERISK, BELL_RINGING, CARET_DOWN, CARET_LEFT, CARET_RIGHT, CARET_UP_DOWN,
    CHAT_TEXT, CHECK, CHECK_CIRCLE, CHECK_SQUARE, CHECKS, CIRCLE_DASHED, CLIPBOARD_TEXT, CLOCK,
    COINS, COPY, CROWN, DESKTOP, DEVICE_MOBILE, DOTS_THREE_VERTICAL, DOWNLOAD_SIMPLE, EYE, FILE,
    FILES, FOLDER, GEAR, GLOBE, HAND_PALM, HOURGLASS, IMAGE, KEY, KEYBOARD, LAPTOP, LIGHTNING,
    LOCK, LOCK_OPEN, MAGNIFYING_GLASS, MOON, PAPER_PLANE_RIGHT, PAPERCLIP, PENCIL_SIMPLE, PLUGS,
    PLUS, PROHIBIT, QR_CODE, ROBOT, SHIELD_CHECK, SIGN_IN, SIGN_OUT, SQUARE, STACK, SUN,
    TERMINAL_WINDOW, TEXT_T, TRASH, TRAY, TREE_STRUCTURE, USER, USER_CHECK, USER_PLUS, USERS_THREE,
    WARNING, WARNING_CIRCLE, WIFI_SLASH, WRENCH, X, X_CIRCLE,
};

/// Words as they are read out or copied, without the signs before the names.
pub fn without(words: &str) -> String {
    let mut said = String::with_capacity(words.len());
    let mut letters = words.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\u{e000}'..='\u{f8ff}' => drop(letters.next_if_eq(&'\u{a0}')),
            _ => said.push(letter),
        }
    }
    said
}

/// Leaves the signs out of what is copied with the mouse.
pub struct Copies;

impl Plugin for Copies {
    fn debug_name(&self) -> &'static str {
        "copies without signs"
    }

    fn output_hook(&mut self, _ctx: &Context, output: &mut FullOutput) {
        for command in &mut output.platform_output.commands {
            if let OutputCommand::CopyText(words) = command {
                *words = without(words);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_is_not_copied() {
        let words = format!("ask {ROBOT}\u{a0}docs@desk, at\u{a0}once");
        assert_eq!(without(&words), "ask docs@desk, at\u{a0}once");
    }

    #[test]
    fn nothing_that_is_copied_has_a_sign() {
        let ctx = Context::default();
        ctx.add_plugin(Copies);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.ctx().copy_text(format!("{ROBOT}\u{a0}docs@desk"));
        });
        output.textures_delta.clear();
        let commands = &output.platform_output.commands;
        let is_plain = |one: &OutputCommand| matches!(one, OutputCommand::CopyText(words) if words == "docs@desk");
        assert!(commands.iter().any(is_plain));
    }
}
