//! Starts the process that looks into a file, and waits for what it found.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

use crate::{
    Content, View, ViewError, child,
    limits::{MAX_ANSWER, PATIENCE},
};

/// Waits for another process, so do not use it where a screen is drawn.
#[derive(Debug, Clone)]
pub struct Viewer {
    program: PathBuf,
    patience: Duration,
}

impl Viewer {
    /// Uses the program that runs now, which has to call `child::run` when it starts.
    pub fn own() -> Result<Self, ViewError> {
        // This is the same program also after an update put another one in its place.
        let same = Path::new("/proc/self/exe");
        match cfg!(target_os = "linux") && same.exists() {
            true => Ok(Self::at(same.to_owned())),
            false => std::env::current_exe().map(Self::at).map_err(io_error),
        }
    }

    pub fn at(program: PathBuf) -> Self {
        Self {
            program,
            patience: PATIENCE,
        }
    }

    /// For tests.
    pub fn with_patience(self, patience: Duration) -> Self {
        Self { patience, ..self }
    }

    /// What to show of a file.
    pub fn view(&self, path: &Path) -> Result<View, ViewError> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let about = path.metadata().map_err(io_error)?;
        if !about.is_file() {
            return Ok(View {
                name: name.into_owned(),
                size: about.len(),
                cut: false,
                exact: false,
                content: Content::Other,
            });
        }
        let answer = self.ask(path, &[child::ABOUT, &name])?;
        let view: View = serde_json::from_slice(&answer).map_err(|_| ViewError::Unreadable)?;
        Ok(View {
            size: about.len(),
            ..view
        })
    }

    /// A page of a PDF as a PNG. The first page is 1, and the width is in pixels. A very
    /// long page gets fewer.
    pub fn page(&self, path: &Path, number: usize, width: u32) -> Result<Vec<u8>, ViewError> {
        self.ask(
            path,
            &[child::PAGE, &number.to_string(), &width.to_string()],
        )
    }

    fn ask(&self, path: &Path, arguments: &[&str]) -> Result<Vec<u8>, ViewError> {
        let until = Instant::now() + self.patience;
        let mut command = Command::new(&self.program);
        command
            .arg(child::COMMAND)
            .args(arguments)
            .stdin(File::open(path).map_err(io_error)?)
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        hide(&mut command);
        let mut process = Ending(command.spawn().map_err(io_error)?);
        let output = process.0.stdout.take();
        let output = output.ok_or_else(|| ViewError::Io("it has no output".into()))?;
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let mut answer = Vec::new();
            let read = output.take(MAX_ANSWER + 1).read_to_end(&mut answer);
            send.send(read.map(|_| answer))
        });
        let answer = receive
            .recv_timeout(self.patience)
            .map_err(|_| ViewError::TooSlow)?
            .map_err(io_error)?;
        if answer.len() as u64 > MAX_ANSWER {
            return Err(ViewError::TooLarge);
        }
        // It has said everything, so it ends at once.
        loop {
            match process.0.try_wait().map_err(io_error)? {
                Some(status) if status.success() => return Ok(answer),
                Some(status) => return Err(ViewError::of_exit(status.code())),
                None if Instant::now() > until => return Err(ViewError::TooSlow),
                None => std::thread::sleep(Duration::from_millis(1)),
            }
        }
    }
}

/// Never leaves the process behind.
struct Ending(Child);

impl Drop for Ending {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Without this, a terminal appears for a moment.
#[cfg(windows)]
fn hide(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(NO_WINDOW);
}

#[cfg(not(windows))]
fn hide(_: &mut Command) {}

fn io_error(error: std::io::Error) -> ViewError {
    ViewError::Io(error.to_string())
}
