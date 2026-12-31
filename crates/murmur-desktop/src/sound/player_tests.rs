//! With players that only write down what they get. Nothing here makes a sound.
#![allow(clippy::unwrap_used)]

use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use super::*;

/// A folder with programs that are shell scripts.
fn programs(all: &[(&str, &str)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (name, script) in all {
        let path = folder.path().join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    folder
}

fn player(folder: &Path) -> Player {
    Player::find(System::Linux, &[folder.to_owned()]).unwrap()
}

fn code(result: Result<(), Failure>) -> String {
    result.map_or_else(|failure| failure.code, |()| "heard".into())
}

/// Writes down the size of the file and its name.
fn notes(folder: &Path) -> String {
    format!(
        "wc -c < \"$1\" >> {0}/log; echo \"$1\" >> {0}/log",
        folder.display()
    )
}

#[test]
fn a_player_gets_the_whole_sound_and_nothing_is_left_behind() {
    let log = tempfile::tempdir().unwrap();
    let folder = programs(&[("paplay", &notes(log.path()))]);
    let player = player(folder.path());
    assert_eq!(player.name(), "paplay");
    let wav = murmur_core::Sound::Call.wav(50);
    player.play(&wav).unwrap();
    let said = fs::read_to_string(log.path().join("log")).unwrap();
    let (size, file) = said.trim().split_once('\n').unwrap();
    assert_eq!(size.trim().parse(), Ok(wav.len()));
    assert!(!Path::new(file).exists(), "{file} is still there");
}

#[test]
fn the_next_player_is_used_if_the_sound_system_of_the_first_does_not_run() {
    let log = tempfile::tempdir().unwrap();
    let aplay = format!("shift; {}", notes(log.path()));
    let folder = programs(&[("pw-play", "exit 1"), ("aplay", &aplay)]);
    player(folder.path()).play(b"RIFF").unwrap();
    assert!(log.path().join("log").exists());
    let folder = programs(&[("pw-play", "exit 1")]);
    let failed = player(folder.path()).play(b"RIFF");
    assert_eq!(code(failed), "sound.failed");
}

#[test]
fn a_computer_without_a_player_says_which_ones_would_do() {
    let folder = programs(&[]);
    let found = Player::find(System::Linux, &[folder.path().to_owned()]);
    let failure = found.err().unwrap();
    assert_eq!(failure.code, "sound.no_player");
    assert!(failure.why.contains("pw-play"), "{failure:?}");
}

#[test]
fn a_muted_computer_and_one_without_an_output_are_passed_over() {
    let heard = |others: &[(&str, &str)]| {
        let all = [&[("pw-play", "exit 0")], others].concat();
        let folder = programs(&all);
        code(player(folder.path()).is_heard())
    };
    assert_eq!(heard(&[]), "heard");
    assert_eq!(heard(&[("wpctl", "echo 'Volume: 0.40'")]), "heard");
    assert_eq!(
        heard(&[("wpctl", "echo 'Volume: 0.40 [MUTED]'")]),
        "sound.muted"
    );
    assert_eq!(heard(&[("wpctl", "echo 'Volume: 0.00'")]), "sound.muted");
    let pulse = |mute: &str, sink: &str| {
        format!("case $1 in get-default-sink) echo {sink};; *) echo 'Mute: {mute}';; esac")
    };
    assert_eq!(
        heard(&[("pactl", &pulse("yes", "speakers"))]),
        "sound.muted"
    );
    assert_eq!(heard(&[("pactl", &pulse("no", "speakers"))]), "heard");
    assert_eq!(
        heard(&[("pactl", &pulse("no", "auto_null"))]),
        "sound.no_output"
    );
    // One that hangs or fails says nothing, and that is no reason for silence.
    assert_eq!(heard(&[("wpctl", "exec sleep 5")]), "heard");
}

#[test]
fn a_player_that_hangs_is_ended() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "exec sleep 30"]);
    let started = Instant::now();
    run(command, Duration::from_millis(100)).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(5));
}
