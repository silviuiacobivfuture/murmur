//! A hook that is stopped somewhere between asking for messages and showing
//! them. No message may be lost that way, and at most it is shown twice.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::Shutdown,
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use super::{Desk, PATIENCE, apart};

/// Longer than a hook that is only slow ever needs to show something.
const STILL: Duration = Duration::from_millis(900);

/// Passes on what a hook and the daemon say to each other, line by line, until
/// it stops the hook at one of them.
struct Between {
    /// Its process ID, for as long as no other process can have that.
    hook: Mutex<Option<u32>>,
    lines: AtomicU32,
    /// The line to stop at.
    at: u32,
    /// Whether that line still arrives.
    arrives: bool,
}

impl Between {
    fn listen(self: &Arc<Self>, socket: &Path, daemon: PathBuf) {
        let listener = UnixListener::bind(socket).unwrap();
        let between = self.clone();
        std::thread::spawn(move || {
            for hook in listener.incoming() {
                let (hook, daemon) = (hook.unwrap(), UnixStream::connect(&daemon).unwrap());
                let ends = [(&hook, &daemon), (&daemon, &hook)];
                for (from, to) in ends.map(|(a, b)| (a.try_clone(), b.try_clone())) {
                    let between = between.clone();
                    std::thread::spawn(move || between.pass(from.unwrap(), to.unwrap()));
                }
            }
        });
    }

    fn pass(&self, from: UnixStream, mut to: UnixStream) {
        for line in BufReader::new(from).lines().map_while(Result::ok) {
            let stops = self.lines.fetch_add(1, Ordering::SeqCst) == self.at;
            if !stops || self.arrives {
                let _ = to.write_all((line + "\n").as_bytes());
            }
            if stops {
                self.stop();
                break;
            }
        }
        let _ = to.shutdown(Shutdown::Both);
    }

    /// It stands still for a while first, as on a busy machine.
    fn stop(&self) {
        let known = self.hook.lock().unwrap();
        let Some(hook) = *known else { return };
        let signal = |name: &str| {
            let command = format!("kill -{name} {hook}");
            // Fails if it was done already.
            let mut shell = Command::new("sh");
            shell.args(["-c", &command]).stderr(Stdio::null());
            shell.status().unwrap();
        };
        signal("STOP");
        std::thread::sleep(STILL);
        signal("KILL");
    }
}

/// What a hook shows if it is stopped there, and whether it was stopped.
pub fn stopped(
    desk: &Desk,
    mut hook: Command,
    input: &str,
    at: u32,
    arrives: bool,
) -> (String, bool) {
    let folder = tempfile::tempdir().unwrap();
    let socket = folder.path().join("between.sock");
    let between = Arc::new(Between {
        hook: Mutex::new(None),
        lines: AtomicU32::new(0),
        at,
        arrives,
    });
    between.listen(&socket, desk.socket());
    let mut known = between.hook.lock().unwrap();
    let mut hook = hook.env("MURMUR_SOCKET", &socket).spawn().unwrap();
    *known = Some(hook.id());
    drop(known);
    let mut stdin = hook.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let mut shown = String::new();
    let mut output = hook.stdout.take().unwrap();
    output.read_to_string(&mut shown).unwrap();
    let mut errors = hook.stderr.take().unwrap();
    errors.read_to_string(&mut shown).unwrap();
    // The last line may still be on its way when the hook has ended.
    std::thread::sleep(Duration::from_millis(500));
    let was_stopped = between.lines.load(Ordering::SeqCst) > at;
    // Only after this may the system give its ID to another process.
    *between.hook.lock().unwrap() = None;
    hook.wait().unwrap();
    (shown, was_stopped)
}

#[test]
fn no_message_is_lost_wherever_a_hook_is_stopped() {
    if !apart::is_outside() {
        return;
    }
    let desk = Desk::new();
    let claude = desk.agent();
    for event in ["user-prompt-submit", "wait"] {
        for arrives in [false, true] {
            for at in 0.. {
                let text = format!("{event} {arrives} {at}.");
                desk.human(&["send", "builder@desk", &text]);
                let input = r#"{"session_id":"s1","prompt":"go on"}"#;
                let hook = desk.command_of(&claude, &["hook", event]);
                let (first, was_stopped) = stopped(&desk, hook, input, at, arrives);
                let mut shown = first.matches(&text).count();
                let started = Instant::now();
                // The daemon may need a moment to notice the end.
                let mut again = 0;
                while again == 0 && (shown == 0 || started.elapsed() < Duration::from_secs(1)) {
                    assert!(started.elapsed() < PATIENCE, "lost: {text}");
                    let hook = desk.command_of(&claude, &["hook", "user-prompt-submit"]);
                    let next = String::from_utf8(desk.run(hook, input).stdout).unwrap();
                    again = next.matches(&text).count();
                }
                shown += again;
                assert!((1..=2).contains(&shown), "{shown} times: {text}");
                if !was_stopped {
                    assert!(at >= 5, "only {at} steps");
                    assert_eq!(shown, 1, "{text}");
                    break;
                }
            }
        }
    }
}
