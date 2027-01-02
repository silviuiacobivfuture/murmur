//! The Human sees another machine of theirs in a stream of Moonlight, and the key arrived at
//! the one in front of them. So the other one does it, in its own window, and this one only
//! says what came of it. Nothing on this one changes.

use std::{
    fs,
    net::{IpAddr, ToSocketAddrs},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use murmur_cli::exit;
use murmur_desktop::{
    press::{self, Kind},
    stream,
};
use murmur_proto::{
    ClipboardUse, ControlAsk, ControlReply, Failure, KeyAct, Pressed, Reply, Request, StreamOf,
};
use tokio::task::block_in_place;

use super::{ask, connect, unexpected, words};
use crate::{Outcome, companion, hotkeys, settings::Settings, start_again};

/// To find the address of a name.
const FINDING: Duration = Duration::from_secs(2);
/// A paste of large files goes on for longer, and nobody waits for it.
const WAITING: Duration = Duration::from_secs(35);
const LOOK: Duration = Duration::from_millis(50);
/// For the command that does it on the other machine.
pub(crate) const RESULT: &str = "in-stream";

/// `None` if no stream is in front.
pub(super) async fn press(act: KeyAct, used: &mut ClipboardUse) -> Option<Outcome> {
    let focus = block_in_place(|| press::focus(None)).ok()?;
    if focus.kind != Kind::Stream {
        return None;
    }
    used.keys = "none here, since Moonlight is in front".into();
    let asked = async {
        if !Settings::load().screen.streams {
            return Err(stayed("\"Keys in a stream\" is off on this computer"));
        }
        let of = block_in_place(|| shown(stream::shown(&focus)));
        if !of.is_valid() {
            return Err(stayed("murmur cannot see which computer Moonlight shows"));
        }
        let mut client = connect().await?;
        let request = Request::Control(ControlAsk::Press { act, of });
        match ask(&mut client, &request).await {
            Ok(Reply::Control(ControlReply::Pressed { machine, done })) => Ok((machine, done)),
            Ok(_) => Err(unexpected()),
            // What went wrong there is for the Human as it is.
            Err(failure) if !is_about_way(&failure.code) => Err(failure),
            Err(failure) => Err(Failure {
                code: failure.code,
                ..stayed(&format!("{}: {}", failure.message, failure.why))
            }),
        }
    };
    let (machine, done) = match asked.await {
        Ok(done) => done,
        Err(failure) => return Some(Err(failure)),
    };
    used.found = format!("{} on {machine}", done.found);
    if let Some((title, body)) = told(act, machine.as_str(), &done) {
        println!("{title}");
        words::note(
            used,
            companion::tell_if_wanted(&title, |_| body.clone()).await,
        );
    }
    Some(Ok(exit::OK))
}

/// The key did not get there, so nothing happened on either machine.
fn is_about_way(code: &str) -> bool {
    ["stream.", "control.", "versions."]
        .iter()
        .any(|start| code.starts_with(start))
}

fn stayed(why: &str) -> Failure {
    Failure {
        code: "press.stream".into(),
        message: "the key did not reach the computer in the stream".into(),
        why: why.into(),
        fix: hotkeys::stream::instead(),
    }
}

fn told(act: KeyAct, machine: &str, done: &Pressed) -> Option<(String, String)> {
    let found = &done.found;
    let (all, pasting) = match act {
        KeyAct::Copy => ("Copied", false),
        KeyAct::Add => ("Added", false),
        KeyAct::Paste => ("Pasted", true),
    };
    Some(match done {
        Pressed { goes_on: true, .. } => (
            format!("{machine} is not finished yet"),
            "It goes on there, and says when it is done.".into(),
        ),
        // The same key did it there already, and that machine said so.
        _ if found.is_empty() => return None,
        Pressed { by_hand: true, .. } if pasting => (
            format!("Now press {} in the stream: {found}", press::usual_paste()),
            format!("It is on the clipboard of {machine}, which could not paste it."),
        ),
        _ => (format!("{all} on {machine}: {found}"), String::new()),
    })
}

/// With the addresses of the names, since the other machine knows its own.
fn shown(names: Vec<String>) -> StreamOf {
    let (send, found) = mpsc::channel();
    let wanted = names.clone();
    thread::spawn(move || {
        for name in wanted {
            // Moonlight takes a port after the name as well.
            let all = (name.as_str(), 0).to_socket_addrs();
            let all = all.or_else(|_| name.to_socket_addrs());
            let all: Vec<IpAddr> = all.into_iter().flatten().map(|one| one.ip()).collect();
            let _ = send.send(all);
        }
    });
    let begun = Instant::now();
    let mut addresses = Vec::new();
    for _ in &names {
        let left = FINDING.saturating_sub(begun.elapsed());
        addresses.extend(found.recv_timeout(left).unwrap_or_default());
    }
    addresses.truncate(8);
    StreamOf { names, addresses }
}

/// On the machine in the stream: what the key does here. Without `act`: whether it could.
pub(crate) fn here(act: Option<KeyAct>) -> Result<Option<Pressed>, Failure> {
    let refused = |code: &str, why: &str| Failure {
        code: code.into(),
        ..stayed(why)
    };
    if !Settings::load().screen.streams {
        return Err(refused(
            "stream.off",
            "that computer takes no keys from a stream",
        ));
    }
    if !stream::is_streamed() {
        return Err(refused(
            "stream.none",
            "nobody sees that computer in a stream now",
        ));
    }
    let Some(act) = act else {
        return Ok(None);
    };
    let file = Answer::new()?;
    let broken = |error: std::io::Error| super::io("start its own program", &error);
    let (command, more) = match act {
        KeyAct::Copy => ("copy", None),
        KeyAct::Add => ("copy", Some("--add")),
        KeyAct::Paste => ("paste", None),
    };
    let mut process = start_again(command).map_err(broken)?;
    process.args(more).arg("--notify");
    process.arg(format!("--{RESULT}")).arg(&file.0);
    // It lives longer than this program if it has to, so it must not hold its output open.
    process.stdin(Stdio::null()).stdout(Stdio::null());
    let child = process.spawn().map_err(broken)?;
    if !has_ended(child) {
        return Ok(Some(Pressed {
            goes_on: true,
            ..Pressed::default()
        }));
    }
    let text = fs::read_to_string(&file.0).unwrap_or_default();
    // The same key arrived here as well, and was faster.
    let Ok(used) = serde_json::from_str::<ClipboardUse>(&text) else {
        return Ok(Some(Pressed::default()));
    };
    match used.failure {
        Some(failure) => Err(failure),
        None => Ok(Some(Pressed {
            by_hand: act == KeyAct::Paste && !used.keys.starts_with("pressed"),
            found: used.found,
            goes_on: false,
        })),
    }
}

fn has_ended(mut child: Child) -> bool {
    let begun = Instant::now();
    while begun.elapsed() < WAITING {
        if !matches!(child.try_wait(), Ok(None)) {
            return true;
        }
        thread::sleep(LOOK);
    }
    false
}

/// Where the command writes what it did, as the log has it. Gone when nobody waits any more.
struct Answer(PathBuf);

impl Answer {
    fn new() -> Result<Self, Failure> {
        let name = format!("{RESULT}-{}", std::process::id());
        let path = murmur_cli::data_folder().join(name);
        fs::write(&path, "").map_err(|error| super::io("note what it does", &error))?;
        Ok(Self(path))
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(super) fn say(path: &Path, used: &ClipboardUse) {
    if path.exists() {
        let text = serde_json::to_string(used).unwrap_or_default();
        let _ = fs::write(path, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_names_the_machine_and_a_step_that_is_left() {
        let done = |by_hand, goes_on| Pressed {
            found: "1 file".into(),
            by_hand,
            goes_on,
        };
        let title = |act, done| told(act, "desk", &done).map(|(title, _)| title);
        let all = [
            (KeyAct::Copy, "Copied on desk: 1 file"),
            (KeyAct::Add, "Added on desk: 1 file"),
            (KeyAct::Paste, "Pasted on desk: 1 file"),
        ];
        for (act, expected) in all {
            assert_eq!(title(act, done(false, false)).unwrap(), expected);
            assert_eq!(title(act, Pressed::default()), None);
        }
        let left = title(KeyAct::Paste, done(true, false)).unwrap();
        let keys = press::usual_paste();
        assert_eq!(left, format!("Now press {keys} in the stream: 1 file"));
        let long = title(KeyAct::Paste, done(false, true)).unwrap();
        assert_eq!(long, "desk is not finished yet");
    }

    #[test]
    fn an_address_is_found_and_a_name_stays_a_name() {
        let of = shown(vec!["192.0.2.7".into(), "192.0.2.8:47989".into()]);
        let expected: [IpAddr; 2] = ["192.0.2.7", "192.0.2.8"].map(|one| one.parse().unwrap());
        assert_eq!(of.addresses, expected);
        assert_eq!(of.names.len(), 2);
    }
}
