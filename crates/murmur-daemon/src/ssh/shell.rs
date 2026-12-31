//! Runs one command in the shell of this machine's user, with nobody at a terminal.

use std::{
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

use murmur_proto::{RUN_BYTES, RUN_SECONDS, RunResult, SshProblem};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::{Child, Command},
    time::timeout,
};

use crate::start::NOT_INHERITED;

/// What a program that ended may still have to say.
const DRAIN: Duration = Duration::from_millis(500);

/// Exactly `command` is what the shell gets.
fn shell(command: &str) -> Result<Command, SshProblem> {
    #[cfg(windows)]
    {
        // It would run the first line and drop the others.
        if command.contains('\n') {
            return Err(SshProblem::Command("Windows takes only one line".into()));
        }
        let mut shell = Command::new("cmd.exe");
        shell.raw_arg("/D /S /C \"").raw_arg(command).raw_arg("\"");
        Ok(shell)
    }
    #[cfg(not(windows))]
    {
        const KNOWN: [&str; 6] = ["sh", "bash", "zsh", "fish", "dash", "ksh"];
        let own = std::env::var_os("SHELL").map(std::path::PathBuf::from);
        let own = own.filter(|shell| {
            let name = shell.file_name().and_then(|name| name.to_str());
            shell.is_absolute() && name.is_some_and(|name| KNOWN.contains(&name))
        });
        let mut shell = Command::new(own.unwrap_or_else(|| "/bin/sh".into()));
        // As a login, so that programs are found as in a terminal.
        shell.args(["-l", "-c", command]).process_group(0);
        Ok(shell)
    }
}

/// Ends the command with all that it started, whatever happens here.
struct Group(Option<u32>);

impl Group {
    fn end(&mut self) {
        let Some(id) = self.0.take() else { return };
        #[cfg(unix)]
        {
            let id = i32::try_from(id)
                .ok()
                .and_then(rustix::process::Pid::from_raw);
            if let Some(id) = id {
                let _ = rustix::process::kill_process_group(id, rustix::process::Signal::KILL);
            }
        }
        #[cfg(windows)]
        {
            let mut end = std::process::Command::new("taskkill");
            let _ = end.args(["/T", "/F", "/PID", &id.to_string()]).output();
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.end();
    }
}

pub(super) async fn run(command: &str, folder: &Path) -> Result<RunResult, SshProblem> {
    run_for(command, folder, Duration::from_secs(RUN_SECONDS.into())).await
}

async fn run_for(command: &str, folder: &Path, limit: Duration) -> Result<RunResult, SshProblem> {
    let mut shell = shell(command)?;
    for name in NOT_INHERITED {
        shell.env_remove(name);
    }
    shell
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let begun = Instant::now();
    let failed = |error: std::io::Error| SshProblem::Failed(error.to_string());
    let mut child = shell.spawn().map_err(failed)?;
    let mut group = Group(child.id());
    let (mut said, mut complained) = (Kept::default(), Kept::default());
    let ended = timeout(limit, listen(&mut child, &mut said, &mut complained)).await;
    // Also what goes on in the background.
    group.end();
    let status = match &ended {
        Ok(status) => status
            .as_ref()
            .ok()
            .and_then(std::process::ExitStatus::code),
        Err(_) => None,
    };
    let is_cut = said.is_cut() || complained.is_cut();
    Ok(RunResult {
        code: status,
        output: said.text(),
        errors: complained.text(),
        is_cut,
        too_long: ended.is_err(),
        millis: u64::try_from(begun.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

async fn listen(
    child: &mut Child,
    said: &mut Kept,
    complained: &mut Kept,
) -> std::io::Result<std::process::ExitStatus> {
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let read = async { tokio::join!(said.read(out), complained.read(err)) };
    tokio::pin!(read);
    tokio::select! {
        _ = &mut read => child.wait().await,
        // Something it started can hold the pipe open for good.
        ended = child.wait() => {
            let _ = timeout(DRAIN, &mut read).await;
            ended
        }
    }
}

/// The beginning and the end of what a program says.
#[derive(Default)]
struct Kept {
    head: Vec<u8>,
    tail: std::collections::VecDeque<u8>,
    left_out: usize,
}

impl Kept {
    async fn read(&mut self, from: Option<impl AsyncRead + Unpin>) {
        let Some(mut from) = from else { return };
        let mut buffer = [0; 8192];
        while let Ok(count @ 1..) = from.read(&mut buffer).await {
            self.add(&buffer[..count]);
        }
    }

    fn add(&mut self, bytes: &[u8]) {
        const HALF: usize = RUN_BYTES / 2;
        let (first, rest) = bytes.split_at(bytes.len().min(HALF - self.head.len()));
        self.head.extend(first);
        self.tail.extend(rest);
        let surplus = self.tail.len().saturating_sub(HALF);
        self.tail.drain(..surplus);
        self.left_out += surplus;
    }

    fn is_cut(&self) -> bool {
        self.left_out > 0
    }

    fn text(mut self) -> String {
        let gap = match self.left_out {
            0 => String::new(),
            count => format!("\n[murmur left out {count} bytes]\n"),
        };
        self.head.extend(gap.into_bytes());
        self.head.extend(self.tail);
        String::from_utf8_lossy(&self.head).into_owned()
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use super::*;

    async fn ran(command: &str, millis: u64) -> RunResult {
        let limit = Duration::from_millis(millis);
        run_for(command, Path::new("/"), limit).await.unwrap()
    }

    #[tokio::test]
    async fn the_shell_gets_the_command_as_it_is() {
        let done = ran(
            "echo \"$0 'a  b'\" \"\\$HOME\"; echo no >&2\nexit 3",
            20_000,
        )
        .await;
        assert!(done.output.ends_with("'a  b' $HOME\n"), "{done:?}");
        assert!(done.errors.contains("no\n"));
        assert_eq!(
            (done.code, done.too_long, done.is_cut),
            (Some(3), false, false)
        );
        // Nobody can answer it.
        assert_eq!(ran("read x || echo none", 20_000).await.output, "none\n");
    }

    #[tokio::test]
    async fn everything_ends_with_the_command() {
        let folder = tempfile::tempdir().unwrap();
        let mark = folder.path().join("mark");
        let late = format!("(sleep 1.5; touch {}) &", mark.display());
        assert_eq!(ran(&late, 20_000).await.code, Some(0));
        let slow = ran(&format!("{late} sleep 30"), 700).await;
        assert!(slow.too_long && slow.code.is_none());
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(!mark.exists());
    }

    #[tokio::test]
    async fn of_long_output_both_ends_stay() {
        let done = ran(
            "echo first; head -c 200000 /dev/zero | tr '\\0' x; echo last",
            20_000,
        )
        .await;
        assert!(done.is_cut && done.output.len() < RUN_BYTES + 100);
        assert!(done.output.starts_with("first\n") && done.output.ends_with("last\n"));
        assert!(done.output.contains("[murmur left out "));
    }
}
