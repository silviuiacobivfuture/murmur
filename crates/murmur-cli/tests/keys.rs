//! What `murmur doctor` and `murmur fix` say about the hotkeys.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{World, daemon, healthy, ran, status};
use murmur_cli::Hotkeys;
use murmur_proto::Failure;

fn good() -> Hotkeys {
    Hotkeys {
        place: "i3".into(),
        installed: true,
        copy: "Ctrl+Alt+Super+C".into(),
        paste: "Ctrl+Alt+Super+V".into(),
        ..Hotkeys::default()
    }
}

async fn doctor(hotkeys: fn(bool) -> Option<Hotkeys>) -> String {
    let mut world = World::new();
    world.env.hotkeys = hotkeys;
    world.run(&["doctor"], daemon(status(), vec![])).await;
    world.out.text()
}

#[tokio::test]
async fn doctor_names_the_keys_of_this_machine() {
    let text = doctor(|_| Some(good())).await;
    assert!(text.contains("Ctrl+Alt+Super+C copies and"), "{text}");
    assert!(!text.contains("usual"), "{text}");
    // Other keys are a choice, so this is no warning.
    let text = doctor(|_| {
        Some(Hotkeys {
            copy: "Alt+Shift+Super+C".into(),
            usual: Some("murmur hotkeys install --copy Ctrl+Alt+Super+C".into()),
            ..good()
        })
    })
    .await;
    let line = text.lines().find(|line| line.contains("Hotkeys")).unwrap();
    assert!(
        line.contains("✓ ok") && line.contains("Alt+Shift+Super+C"),
        "{text}"
    );
    assert!(text.contains("not the usual keys"), "{text}");
    // A server has none.
    assert!(!doctor(|_| None).await.contains("Hotkeys"));
}

#[tokio::test]
async fn doctor_says_why_keys_do_nothing() {
    let text = doctor(|_| {
        Some(Hotkeys {
            not_loaded: true,
            ..good()
        })
    })
    .await;
    assert!(text.contains("✗ problem  Hotkeys"), "{text}");
    assert!(text.contains("i3-msg reload"), "{text}");
    let text = doctor(|_| Some(Hotkeys::default())).await;
    assert!(text.contains("! warning  Hotkeys"), "{text}");
    assert!(text.contains("murmur hotkeys install"), "{text}");
    let text = doctor(|daemon_runs| {
        Some(Hotkeys {
            no_desktop_part: daemon_runs,
            ..good()
        })
    })
    .await;
    assert!(text.contains("! warning  Desktop part"), "{text}");
    let text = doctor(|_| {
        let refused = Failure {
            code: "hotkey.taken".into(),
            message: "the key is taken".into(),
            why: "a game has it".into(),
            fix: "choose another one".into(),
        };
        Some(Hotkeys {
            refused: Some(refused),
            ..good()
        })
    })
    .await;
    assert!(text.contains("a game has it"), "{text}");
    assert!(text.contains("choose another one"), "{text}");
}

#[tokio::test]
async fn fix_sets_the_keys_up_and_loads_them() {
    let mut state = status();
    state.machines[1].online = true;
    for (hotkeys, command) in [
        (
            (|_| Some(Hotkeys::default())) as fn(bool) -> Option<Hotkeys>,
            "/opt/murmur hotkeys install",
        ),
        (
            |_| {
                Some(Hotkeys {
                    not_loaded: true,
                    ..good()
                })
            },
            "i3-msg -q reload",
        ),
    ] {
        let mut world = World::new();
        world.env.hotkeys = hotkeys;
        world.person(&["y"]);
        world.run(&["fix"], daemon(state.clone(), vec![])).await;
        let commands = world.commands.lock().unwrap().join("\n");
        assert!(commands.contains(command), "{commands}");
        assert_eq!(world.prompts.lock().unwrap().len(), 1);
    }
    // It says what went wrong instead.
    let mut world = World::new();
    world.env.hotkeys = |_| Some(Hotkeys::default());
    world.system(|line| match line {
        l if l.contains("hotkeys install") => ran(false, ""),
        other => healthy(other),
    });
    world.person(&["y"]);
    world.run(&["fix"], daemon(state, vec![])).await;
    let said = world.err.text();
    assert!(said.contains("the hotkeys were not repaired"), "{said}");
}

#[tokio::test]
async fn doctor_says_if_murmur_may_press_no_keys() {
    let text = doctor(|_| {
        Some(Hotkeys {
            not_allowed: true,
            ..good()
        })
    });
    let text = text.await;
    assert!(text.contains("Accessibility"), "{text}");
    // Nobody can change a desktop like this, so it is no warning.
    let text = doctor(|_| {
        Some(Hotkeys {
            two_steps: true,
            ..good()
        })
    });
    let text = text.await;
    assert!(!text.contains("Accessibility"), "{text}");
    assert!(text.contains("press Ctrl+V after the key"), "{text}");
}

#[tokio::test]
async fn doctor_says_what_to_change_in_moonlight() {
    let text = doctor(|_| {
        Some(Hotkeys {
            keeps_keys: Some(true),
            ..good()
        })
    })
    .await;
    assert!(
        text.contains("see `murmur hotkeys`, which says what to change"),
        "{text}"
    );
    let text = doctor(|_| {
        Some(Hotkeys {
            keeps_keys: Some(false),
            ..good()
        })
    })
    .await;
    let line = text.lines().find(|line| line.contains("Moonlight"));
    assert!(line.unwrap().contains("✓ ok"), "{text}");
    assert!(!doctor(|_| Some(good())).await.contains("Moonlight"));
}

#[tokio::test]
async fn doctor_names_programs_that_have_the_same_keys() {
    let text = doctor(|_| {
        Some(Hotkeys {
            taken: Some((
                "Ctrl+Alt+Super+V".into(),
                "PowerToys (Advanced Paste)".into(),
            )),
            voice_over: true,
            ..good()
        })
    })
    .await;
    let uses = "PowerToys (Advanced Paste) uses Ctrl+Alt+Super+V as well";
    assert!(text.contains(uses), "{text}");
    assert!(text.contains("has Ctrl+Option for its own keys"), "{text}");
}
