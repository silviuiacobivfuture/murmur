#![allow(clippy::unwrap_used)]

use super::*;

fn pressed(press: &str) -> bool {
    let named = |key: &Key, modifiers| name(*key, modifiers).is_some_and(|name| name == press);
    let all = [
        Modifiers::NONE,
        Modifiers::COMMAND,
        Modifiers::COMMAND | Modifiers::SHIFT,
        Modifiers::ALT,
        Modifiers::SHIFT,
    ];
    all.into_iter()
        .any(|modifiers| Key::ALL.iter().any(|key| named(key, modifiers)))
}

#[test]
fn every_key_of_the_list_can_be_pressed() {
    for one in KEYS.iter().filter(|one| one.run.is_some()) {
        for press in one.presses.split(' ') {
            assert!(pressed(press), "{press}");
        }
    }
}

#[test]
fn without_letters_only_those_with_another_key_are_told() {
    let shown = |presses: &str| -> Vec<&str> {
        let one = KEYS.iter().find(|one| one.presses == presses).unwrap();
        one.shown(false).collect()
    };
    assert_eq!(shown("j down"), ["down"]);
    assert_eq!(shown("n alt+n"), ["alt+n"]);
    assert_eq!(shown("1–6 ctrl+1–6"), ["ctrl+1–6"]);
    assert_eq!(shown("? f1"), ["?", "f1"]);
    assert_eq!(shown("o"), [""; 0]);
}

#[test]
fn letters_with_shift_or_alt_gr_are_none() {
    assert_eq!(name(Key::A, Modifiers::SHIFT), None);
    let alt_gr = Modifiers::CTRL | Modifiers::ALT | Modifiers::COMMAND;
    assert_eq!(name(Key::A, alt_gr), None);
    // It is above `/` on some keyboards.
    assert_eq!(
        name(Key::Questionmark, Modifiers::SHIFT).as_deref(),
        Some("?")
    );
}
