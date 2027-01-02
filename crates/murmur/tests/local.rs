//! What the daemon asks of the real program, for the Human at another machine.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod apart;
mod sealed;

use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use murmur_client::{Client, ClientError};
use murmur_proto::{
    AtLogin, LocalAsk, LocalReply, LoginAsk, MAX_EDGE, Reply, Request, ScreenChange, ScreenPart,
    ScreenPlace, ScreenSettings, Secret, Spot,
};
use sealed::Home;

/// As the daemon gets it from another machine once that one showed the PIN.
fn ask(socket: &Path, ask: LocalAsk) -> Result<LocalReply, String> {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let mut client = Client::connect(socket).await.unwrap();
        let login = LoginAsk::In {
            password: Secret("correct horse battery".into()),
            once: true,
        };
        client.request(&Request::Login(login)).await.unwrap();
        match client.request(&Request::Local(ask)).await {
            Ok(Reply::Local(reply)) => Ok(reply),
            Err(ClientError::Refused(failure)) => Err(failure.code),
            other => panic!("unexpected {other:?}"),
        }
    })
}

/// Stands in for the real one: it notes each call, and keeps what starts at login.
fn systemctl(home: &Home) {
    let script = r#"#!/bin/sh
echo "$@" >> "$HOME/systemctl"
case "$2" in
  show) echo ActiveState=inactive; echo "UnitFileState=$(cat "$HOME/at-login" 2>/dev/null)" ;;
  enable | disable) echo "$2d" > "$HOME/at-login" ;;
esac
"#;
    let file = home.path("bin/systemctl");
    fs::write(&file, script).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
}

fn at_login(enabled: bool) -> Option<AtLogin> {
    let problem = None;
    Some(AtLogin { enabled, problem })
}

#[test]
fn the_daemon_has_the_program_change_its_settings_and_look_at_the_machine() {
    if !apart::is_outside() {
        return;
    }
    let home = Home::new();
    fs::write(home.path(".config/i3/config"), "").unwrap();
    systemctl(&home);
    let _daemon = home.daemon();
    let socket = home.path("run/daemon.sock");
    let ask = |what| ask(&socket, what);

    let cursor = |shows: &str| LocalAsk::Cursor {
        shows: shows.into(),
    };
    assert!(ask(cursor("all")).unwrap().text.contains("Saved"));
    assert_eq!(ask(cursor("some")).unwrap_err(), "config.value");
    let program = Some("kitty".into());
    ask(LocalAsk::Terminal { program }).unwrap();
    let install = LocalAsk::InstallKeys {
        copy: Some("Super+Alt+Shift+C".into()),
        add: None,
        paste: None,
        window: None,
    };
    let said = ask(install).unwrap().text;
    assert!(said.contains("Alt+Shift+Super+C"), "{said}");

    let place = ask(LocalAsk::Look).unwrap().place.unwrap();
    assert_eq!(place.cursor, "all");
    assert_eq!(place.terminal.as_deref(), Some("kitty"));
    let keys = place.keys.unwrap();
    assert!(keys.installed);
    let copy = keys.keys.iter().find(|key| key.action == "copy").unwrap();
    assert!(copy.keys.contains("Super+C"), "{copy:?}");
    // What murmur shows on the screen, and where. One that is too far gets the longest distance.
    let first = place.screen.unwrap().settings;
    assert_eq!(first, ScreenSettings::default());
    let screen = |change| ask(LocalAsk::Screen { change });
    let place_at = |edge| ScreenChange::Place {
        part: ScreenPart::Progress,
        place: ScreenPlace {
            spot: Spot::BottomLeft,
            edge,
            ..first.files
        },
    };
    screen(place_at(MAX_EDGE + 1)).unwrap();
    let far = ask(LocalAsk::Look).unwrap().place.unwrap();
    assert_eq!(far.screen.unwrap().settings.files.edge, MAX_EDGE);
    screen(place_at(40)).unwrap();
    screen(ScreenChange::Progress { on: false }).unwrap();
    let kept = ask(LocalAsk::Look).unwrap().place.unwrap();
    let kept = kept.screen.unwrap().settings;
    assert_eq!((kept.files.spot, kept.files.edge), (Spot::BottomLeft, 40));
    assert!(!kept.progress);
    // There is no screen that could show a sample.
    assert_eq!(ask(LocalAsk::TryScreen).unwrap_err(), "desktop.no_display");
    // The same as a person sees there.
    let shown = home.ok(&["config"]);
    assert!(shown.contains("cursor         all"), "{shown}");

    let tested = ask(LocalAsk::TestKeys { seconds: 1 }).unwrap().text;
    assert!(tested.contains("No key reached murmur"), "{tested}");

    let checks = ask(LocalAsk::Check).unwrap().checks;
    let level = |name: &str| {
        let check = checks.iter().find(|check| check.name == name);
        check.map(|check| check.level.clone())
    };
    assert_eq!(level("Daemon").as_deref(), Some("ok"), "{checks:?}");
    assert_eq!(level("Room").as_deref(), Some("ok"), "{checks:?}");

    // It starts at login from now on or not, and nothing starts or ends at once.
    assert_eq!(place.at_login, at_login(false));
    for enabled in [true, false] {
        ask(LocalAsk::AtLogin { enabled }).unwrap();
        let place = ask(LocalAsk::Look).unwrap().place.unwrap();
        assert_eq!(place.at_login, at_login(enabled));
    }
    let calls = fs::read_to_string(home.path("systemctl")).unwrap();
    assert!(calls.contains("--user enable murmur.service"), "{calls}");
    assert!(calls.contains("--user disable murmur.service"), "{calls}");
    assert!(
        !calls.contains("--now") && !calls.contains("stop"),
        "{calls}"
    );
    // Where it is missing, the reason comes instead.
    fs::write(
        home.path("bin/systemctl"),
        "#!/bin/sh\necho 'no bus' >&2\nexit 1\n",
    )
    .unwrap();
    let place = ask(LocalAsk::Look).unwrap().place.unwrap();
    let problem = place.at_login.unwrap().problem.unwrap();
    assert_eq!(problem.code, "service.unsupported");
    assert!(problem.why.contains("no bus"), "{problem:?}");

    ask(LocalAsk::RemoveKeys).unwrap();
    let keys = ask(LocalAsk::Look).unwrap().place.unwrap().keys.unwrap();
    assert!(!keys.installed);
    // Nothing would start it again.
    assert_eq!(ask(LocalAsk::Restart).unwrap_err(), "control.by_hand");
    // This program was built, and not installed by an update.
    let refused = ask(LocalAsk::Rollback).unwrap_err();
    assert!(refused.starts_with("update."), "{refused}");
}
