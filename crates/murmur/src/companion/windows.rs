//! Opens murmur's window, and keeps it logged in from one time to the next: the key that
//! the daemon gave to a window is held here in memory, and handed to the next one through
//! a pipe. No file has it, and no command shows it.
//!
//! Others only ask for a window to open, which an agent may do as well. It appears on the
//! screen of the Human.

use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use murmur_client::{ClientError, Lines, Listener};
use murmur_proto::Secret;
use serde::{Deserialize, Serialize};
use tokio::{
    sync::oneshot,
    time::{sleep, timeout},
};

use super::follow::{News, Sender};

/// The window reads its key from standard input, and writes a new one to its output.
pub const HELD: &str = "--held";

static KEY: Mutex<Option<Secret>> = Mutex::new(None);
/// Whether this process is the one that keeps it.
static KEEPS: AtomicBool = AtomicBool::new(false);
const PATIENCE: Duration = Duration::from_secs(2);
/// A box may need a program of its own first.
const BOX_PATIENCE: Duration = Duration::from_secs(6);
const RETRY: Duration = Duration::from_secs(5);
/// What others may ask for.
const KNOWN: [&str; 6] = ["ui", "--toggle", "--notify", "--at", "middle", "edge"];
/// Shows a text in a box of murmur. It has no buttons, whoever asks.
const SAY: &str = "say";
/// The same if the notifications of the system failed.
const SAY_ANYWAY: &str = "say-anyway";
/// The same with buttons that save the pasted files. They do nothing else, whoever asks.
const OFFER: &str = "offer";
/// Shows for a moment where the boxes and the files are.
const SAMPLE: &str = "sample";
/// The longest text that is taken.
const MAX_TEXT: usize = 2_000;
/// Where a desktop puts its permission to come to the front, for what the Human started.
const PERMISSIONS: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];
/// The longest one that is passed on.
const MAX_PERMISSION: usize = 512;

#[derive(Serialize, Deserialize)]
struct Wanted {
    arguments: Vec<String>,
    /// That of whoever asks. Without it, the window could open behind the others.
    permission: Option<String>,
}

fn permission() -> Option<String> {
    let mut all = PERMISSIONS
        .iter()
        .filter_map(|name| std::env::var(name).ok());
    all.find(|one| is_permission(one))
}

fn is_permission(text: &str) -> bool {
    (1..=MAX_PERMISSION).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_graphic())
}

pub(super) fn key() -> Option<Secret> {
    KEY.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn address() -> PathBuf {
    let socket = murmur_client::default_path();
    let name = socket.file_stem().unwrap_or_default().to_string_lossy();
    socket.with_file_name(format!("{name}-desktop"))
}

/// Opens a window with the key, if this process keeps it.
pub(super) fn open(arguments: &[&str], permission: Option<&str>) -> bool {
    if !KEEPS.load(Ordering::Relaxed) {
        return false;
    }
    let program = std::env::current_exe().unwrap_or_else(|_| "murmur".into());
    let mut command = Command::new(program);
    command.args(arguments).arg(HELD);
    // That of this process is used up since it started.
    for name in PERMISSIONS {
        command.env_remove(name);
    }
    if let Some(permission) = permission {
        command.env(PERMISSIONS[0], permission);
    }
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let Ok(mut process) = command.spawn() else {
        return false;
    };
    if let Some(mut input) = process.stdin.take() {
        let key = key().map_or(String::new(), |key| key.0);
        // Without it the window asks for the password.
        let _ = writeln!(input, "{key}");
    }
    let output = process.stdout.take();
    std::thread::spawn(move || {
        let lines = output
            .into_iter()
            .flat_map(|out| BufReader::new(out).lines());
        for line in lines.map_while(Result::ok).filter(|line| is_key(line)) {
            *KEY.lock().unwrap_or_else(PoisonError::into_inner) = Some(Secret(line));
        }
        process.wait()
    });
    true
}

/// As the daemon makes them.
fn is_key(line: &str) -> bool {
    line.len() == 64 && line.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Asks the companion of this desktop for a window. `false` if none answers.
pub async fn ask(arguments: &[&str]) -> bool {
    ask_for(arguments, PATIENCE).await
}

/// Shows a text in a box of murmur. `false`: it has to be told in another way.
pub(super) async fn say(title: &str, body: &str, anyway: bool) -> bool {
    let what = if anyway { SAY_ANYWAY } else { SAY };
    ask_for(&[what, title, body], BOX_PATIENCE).await
}

/// Offers to save the pasted files. `false`: nobody can hear the answer.
pub(super) async fn offer(title: &str, body: &str) -> bool {
    ask_for(&[OFFER, title, body], BOX_PATIENCE).await
}

/// Shows where the boxes and the files are. `false` if nothing can.
pub async fn sample() -> bool {
    ask_for(&[SAMPLE], BOX_PATIENCE).await
}

async fn ask_for(arguments: &[&str], patience: Duration) -> bool {
    let asked = async {
        let mut lines = Lines::new(murmur_client::connect(&address()).await?);
        let arguments = arguments.iter().map(|&one| one.to_owned()).collect();
        let permission = permission();
        let wanted = Wanted {
            arguments,
            permission,
        };
        lines.write(&wanted).await?;
        lines.read::<bool>().await
    };
    matches!(timeout(patience, asked).await, Ok(Ok(Some(true))))
}

/// Opens windows and shows boxes for others, as long as this process runs.
pub(super) async fn keep(news: Sender) {
    KEEPS.store(true, Ordering::Relaxed);
    loop {
        if let Ok(listener) = Listener::bind(&address()).await {
            let _ = serve(listener, &news).await;
        }
        sleep(RETRY).await;
    }
}

/// What has to be shown, and where the answer comes. `None` if it asks for something else.
fn shown(arguments: &[&str]) -> Option<(News, oneshot::Receiver<bool>)> {
    let (answer, told) = oneshot::channel();
    let news = match *arguments {
        [SAMPLE] => News::Sample(answer),
        [what @ (SAY | SAY_ANYWAY | OFFER), title, body]
            if title.len() + body.len() <= MAX_TEXT =>
        {
            News::Say {
                title: title.into(),
                body: body.into(),
                offers_files: what == OFFER,
                anyway: what == SAY_ANYWAY,
                answer,
            }
        }
        _ => return None,
    };
    Some((news, told))
}

async fn serve(mut listener: Listener, news: &Sender) -> Result<(), ClientError> {
    loop {
        let mut lines = Lines::new(listener.accept().await?);
        let Ok(Ok(Some(wanted))) = timeout(PATIENCE, lines.read::<Wanted>()).await else {
            continue;
        };
        let asked: Vec<_> = wanted.arguments.iter().map(String::as_str).collect();
        if let Some((what, told)) = shown(&asked) {
            let is_sent = news.send((String::new(), what)).is_ok();
            // Others do not wait for it.
            tokio::spawn(async move {
                let told = timeout(BOX_PATIENCE, told).await;
                let is_shown = is_sent && matches!(told, Ok(Ok(true)));
                let _ = timeout(PATIENCE, lines.write(&is_shown)).await;
            });
            continue;
        }
        let permission = wanted.permission.filter(|one| is_permission(one));
        let is_known = asked.first() == Some(&"ui") && asked.iter().all(|one| KNOWN.contains(one));
        let is_open = is_known && open(&asked, permission.as_deref());
        let _ = timeout(PATIENCE, lines.write(&is_open)).await;
    }
}

/// What a window that was opened here is logged in with.
pub fn held() -> murmur_window::Key {
    let mut line = String::new();
    let read = std::io::stdin().read_line(&mut line);
    let key = read.is_ok().then(|| line.trim().to_owned());
    let key = key.filter(|key| is_key(key)).map(Secret);
    murmur_window::Key::new(key, |key| {
        let mut output = std::io::stdout();
        // If the companion is gone, the next window asks for the password.
        let _ = writeln!(output, "{}", key.0).and_then(|()| output.flush());
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_key_is_taken_from_what_a_window_says() {
        assert!(is_key(&"a0".repeat(32)));
        assert!(!is_key("murmur: warning"));
        assert!(!is_key(&"zz".repeat(32)));
    }

    #[test]
    fn a_permission_is_one_short_word() {
        assert!(is_permission("gnome-shell/murmur/2210-3-pop_TIME81234"));
        for wrong in ["", "two words", "line\n", &"a".repeat(MAX_PERMISSION + 1)] {
            assert!(!is_permission(wrong), "{wrong:?}");
        }
    }

    #[test]
    fn others_can_show_a_text_but_no_question() {
        let is_said = |arguments: &[&str]| shown(arguments).is_some();
        assert!(is_said(&[OFFER, "Ready to paste: 1 file", "Save it."]));
        assert!(is_said(&[SAY_ANYWAY, "murmur", "Copied."]));
        assert!(is_said(&[SAMPLE]) && is_said(&[SAY, "murmur", "Copied."]));
        for wrong in [
            &[SAY][..],
            &[SAY, "murmur"],
            &[SAY, "Allow it?", "", "Allow"],
            &[SAMPLE, "more"],
            &["ui"],
            &[SAY, "murmur", &"a".repeat(MAX_TEXT)],
        ] {
            assert!(!is_said(wrong), "{wrong:?}");
        }
    }

    #[test]
    fn no_window_with_a_key_opens_outside_the_companion() {
        assert!(!open(&["ui"], None));
    }
}
