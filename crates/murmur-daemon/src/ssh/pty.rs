//! A shell with a terminal of its own. Two threads move the bytes, since a terminal can
//! only be waited for with a call that blocks.

#[cfg(unix)]
pub(super) use self::unix::Pty;
#[cfg(unix)]
pub use self::unix::enter;

#[cfg(unix)]
mod unix {
    use std::{
        ffi::OsStr,
        fs::File,
        io::{self, Read, Write},
        os::{fd::OwnedFd, unix::process::CommandExt},
        path::Path,
        process::{Child, Command, Stdio},
        sync::{Arc, Condvar, Mutex, PoisonError, mpsc},
        thread,
        time::Duration,
    };

    use murmur_proto::SshProblem;
    use rustix::{
        fs::{Mode, OFlags},
        io::{FdFlags, fcntl_setfd},
        process::{Pid, Signal, ioctl_tiocsctty, kill_process, kill_process_group, setsid},
        pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
        termios::{Winsize, tcsetwinsize},
    };
    use tokio::{
        runtime::Builder,
        signal::unix::{SignalKind, signal},
        sync::watch,
    };

    use crate::{hub::lock, ssh::terminal::Said, start::NOT_INHERITED};

    /// What the Human typed and the program has not read.
    const TYPED: usize = 64;
    /// For programs that save something when their terminal goes.
    const GRACE: Duration = Duration::from_millis(500);

    #[derive(Default)]
    struct Shared {
        said: Mutex<Said>,
        taken: Condvar,
        news: watch::Sender<()>,
    }

    pub(in crate::ssh) struct Pty {
        master: File,
        shared: Arc<Shared>,
        keys: mpsc::SyncSender<Vec<u8>>,
        shell: Option<Child>,
    }

    fn failed(error: impl Into<io::Error>) -> SshProblem {
        SshProblem::Failed(error.into().to_string())
    }

    /// The Human's own shell. Any one, since nothing is given to it but keys.
    fn shell() -> std::ffi::OsString {
        let own = std::env::var_os("SHELL");
        let own = own.filter(|shell| Path::new(shell).is_absolute());
        own.unwrap_or_else(|| "/bin/sh".into())
    }

    fn size((columns, rows): (u16, u16)) -> Winsize {
        Winsize {
            ws_row: rows,
            ws_col: columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        }
    }

    impl Pty {
        pub(in crate::ssh) fn open(
            helper: &Path,
            folder: Option<&Path>,
            wanted: (u16, u16),
        ) -> Result<Self, SshProblem> {
            let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).map_err(failed)?;
            // Else each program that the daemon starts would hold it open.
            fcntl_setfd(&master, FdFlags::CLOEXEC).map_err(failed)?;
            grantpt(&master).map_err(failed)?;
            unlockpt(&master).map_err(failed)?;
            let name = ptsname(&master, Vec::new()).map_err(failed)?;
            let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
            let slave = rustix::fs::open(&name, flags, Mode::empty()).map_err(failed)?;
            // macOS refuses a size until the other end is open.
            tcsetwinsize(&master, size(wanted)).map_err(failed)?;
            let shell = start(helper, folder, slave)?;
            let master = File::from(master);
            let shared = Arc::<Shared>::default();
            let (keys, typed) = mpsc::sync_channel::<Vec<u8>>(TYPED);
            let mut pty = Self {
                master: master.try_clone().map_err(failed)?,
                shared: shared.clone(),
                keys,
                shell: Some(shell),
            };
            let (mut reads, mut writes) = (pty.copy()?, master);
            let named = |name: &str| thread::Builder::new().name(name.into());
            named("murmur-terminal-out")
                .spawn(move || listen(&mut reads, &shared))
                .map_err(failed)?;
            named("murmur-terminal-in")
                .spawn(move || {
                    while let Ok(keys) = typed.recv() {
                        if writes.write_all(&keys).is_err() {
                            return;
                        }
                    }
                })
                .map_err(failed)?;
            Ok(pty)
        }

        fn copy(&mut self) -> Result<File, SshProblem> {
            self.master.try_clone().map_err(failed)
        }

        pub(in crate::ssh) fn write(&self, keys: Vec<u8>) -> Result<(), SshProblem> {
            self.keys.try_send(keys).map_err(|error| match error {
                mpsc::TrySendError::Full(_) => {
                    SshProblem::Failed("the program there reads nothing now".into())
                }
                mpsc::TrySendError::Disconnected(_) => SshProblem::TerminalGone,
            })
        }

        pub(in crate::ssh) fn resize(&self, wanted: (u16, u16)) {
            // The program then draws for the size of before.
            let _ = tcsetwinsize(&self.master, size(wanted));
        }

        pub(in crate::ssh) fn news(&self) -> watch::Receiver<()> {
            self.shared.news.subscribe()
        }

        pub(in crate::ssh) fn said<T>(&self, take: impl FnOnce(&mut Said) -> T) -> T {
            let result = take(&mut lock(&self.shared.said));
            self.shared.taken.notify_one();
            result
        }
    }

    /// Ends the shell with what it started. What was made to go on goes on, as after
    /// any other terminal was closed.
    impl Drop for Pty {
        fn drop(&mut self) {
            lock(&self.shared.said).ended = true;
            self.shared.taken.notify_one();
            let Some(mut shell) = self.shell.take() else {
                return;
            };
            let id = i32::try_from(shell.id()).ok().and_then(Pid::from_raw);
            let end = move || {
                if let Some(id) = id.filter(|_| matches!(shell.try_wait(), Ok(None))) {
                    let _ = kill_process(id, Signal::HUP);
                    let _ = kill_process(id, Signal::CONT);
                    thread::sleep(GRACE);
                    if matches!(shell.try_wait(), Ok(None)) {
                        let _ = kill_process_group(id, Signal::KILL);
                    }
                }
                let _ = shell.wait();
            };
            // Without a thread nobody could wait, so it ends when the daemon does.
            let _ = thread::Builder::new().spawn(end);
        }
    }

    fn start(helper: &Path, folder: Option<&Path>, slave: OwnedFd) -> Result<Child, SshProblem> {
        let mut command = Command::new(helper);
        command.arg(crate::TERMINAL_HELPER).arg(shell());
        for name in NOT_INHERITED {
            command.env_remove(name);
        }
        if let Some(folder) = folder {
            command.current_dir(folder);
        }
        let end = || slave.try_clone().map(Stdio::from).map_err(failed);
        command
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env_remove("COLUMNS")
            .env_remove("LINES")
            .stdin(end()?)
            .stdout(end()?)
            .stderr(end()?);
        command.spawn().map_err(failed)
    }

    /// Reads until the last program of the terminal is gone.
    fn listen(master: &mut File, shared: &Shared) {
        let mut part = vec![0; 16 * 1024];
        loop {
            let count = match master.read(&mut part) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                // So a terminal ends on Linux.
                Err(_) => break,
            };
            let mut said = lock(&shared.said);
            while said.is_full() && !said.ended {
                let waited = shared.taken.wait(said);
                said = waited.unwrap_or_else(PoisonError::into_inner);
            }
            if said.ended {
                return;
            }
            said.add(&part[..count]);
            drop(said);
            shared.news.send_replace(());
        }
        lock(&shared.said).ended = true;
        shared.news.send_replace(());
    }

    /// Makes the terminal at its input the one of this process, and becomes the shell. A
    /// program must do this itself, between its start and that of the shell. Returns only
    /// if that failed.
    pub fn enter(shell: &OsStr) -> io::Error {
        if let Err(error) = setsid() {
            return error.into();
        }
        if let Err(error) = ioctl_tiocsctty(io::stdin()) {
            return error.into();
        }
        // Ctrl+C would do nothing if murmur itself was started without it, as shells do
        // for what runs behind them. What is handled here is as usual after `exec`.
        let runtime = match Builder::new_current_thread().enable_io().build() {
            Ok(runtime) => runtime,
            Err(error) => return error,
        };
        let _inside = runtime.enter();
        for kind in [SignalKind::interrupt(), SignalKind::quit()] {
            if let Err(error) = signal(kind) {
                return error;
            }
        }
        Command::new(shell).arg("-l").exec()
    }
}

/// Windows has no such thing that murmur could use without unsafe code.
#[cfg(not(unix))]
pub(super) struct Pty(std::convert::Infallible);

#[cfg(not(unix))]
impl Pty {
    pub(super) fn open(
        _: &std::path::Path,
        _: Option<&std::path::Path>,
        _: (u16, u16),
    ) -> Result<Self, murmur_proto::SshProblem> {
        Err(murmur_proto::SshProblem::NoTerminal(
            std::env::consts::OS.into(),
        ))
    }

    pub(super) fn write(&self, _: Vec<u8>) -> Result<(), murmur_proto::SshProblem> {
        match self.0 {}
    }

    pub(super) fn resize(&self, _: (u16, u16)) {
        match self.0 {}
    }

    pub(super) fn news(&self) -> tokio::sync::watch::Receiver<()> {
        match self.0 {}
    }

    pub(super) fn said<T>(&self, _: impl FnOnce(&mut super::terminal::Said) -> T) -> T {
        match self.0 {}
    }
}
