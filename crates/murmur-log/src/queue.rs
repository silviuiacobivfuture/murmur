//! Takes records without waiting, and writes them in a thread of its own.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel},
    },
    thread,
    time::Duration,
};

use murmur_proto::{LogLevel, LogPart, LogRecord};

use crate::files::{self, Files, Limits, Wanted};

/// More than murmur writes in a busy second.
const WAITING: usize = 1024;
/// The same thing again within this time is one record that counts.
const SAME: Duration = Duration::from_secs(5);

enum Job {
    Write(Box<LogRecord>),
    /// Answers once everything before it is written.
    Flush(SyncSender<()>),
}

/// Ends, with everything written, when the last copy is dropped.
#[derive(Clone)]
pub struct Log {
    folder: PathBuf,
    jobs: SyncSender<Job>,
    missed: Arc<AtomicU64>,
}

impl Log {
    pub fn open(folder: &Path, limits: Limits) -> io::Result<Self> {
        Self::start(folder, Files::open(folder, limits, files::first())?)
    }

    /// For records of another machine, which have their numbers.
    pub fn open_copy(folder: &Path, limits: Limits) -> io::Result<Self> {
        Self::start(folder, Files::open(folder, limits, 1)?)
    }

    fn start(folder: &Path, files: Files) -> io::Result<Self> {
        let (jobs, incoming) = sync_channel(WAITING);
        let missed = Arc::new(AtomicU64::new(0));
        let count = missed.clone();
        thread::Builder::new()
            .name("log".into())
            .spawn(move || run(files, &incoming, &count))?;
        Ok(Self {
            folder: folder.into(),
            jobs,
            missed,
        })
    }

    /// Never waits.
    pub fn write(&self, record: LogRecord) {
        if self.jobs.try_send(Job::Write(Box::new(record))).is_err() {
            self.missed.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Waits until everything before it is written, but not for ever.
    pub fn flush(&self) {
        let (done, written) = sync_channel(1);
        if self.jobs.send(Job::Flush(done)).is_ok() {
            let _ = written.recv_timeout(Duration::from_secs(2));
        }
    }

    /// Can take a moment: it reads files.
    pub fn read(&self, wanted: &Wanted) -> io::Result<Vec<LogRecord>> {
        // What is on the disk is better than nothing.
        self.flush();
        files::read(&self.folder, wanted)
    }
}

fn run(mut files: Files, incoming: &Receiver<Job>, missed: &AtomicU64) {
    // The last one, which may come again.
    let mut held: Option<LogRecord> = None;
    loop {
        let job = match held {
            Some(_) => incoming.recv_timeout(SAME),
            None => incoming.recv().map_err(RecvTimeoutError::from),
        };
        match job {
            Ok(Job::Write(record)) => {
                if let Some(before) = held.as_mut().filter(|before| is_same(before, &record)) {
                    before.times += record.times;
                    continue;
                }
                write(&mut files, held.replace(*record));
                let count = missed.swap(0, Ordering::Relaxed);
                if let Some(record) = held.as_ref().filter(|_| count > 0) {
                    let gap = gap(record, count);
                    write(&mut files, Some(gap));
                }
            }
            Ok(Job::Flush(done)) => {
                write(&mut files, held.take());
                let _ = done.try_send(());
            }
            Err(RecvTimeoutError::Timeout) => write(&mut files, held.take()),
            Err(RecvTimeoutError::Disconnected) => {
                write(&mut files, held.take());
                return;
            }
        }
    }
}

/// A full disk must not end murmur, and there is no better place to say so.
fn write(files: &mut Files, record: Option<LogRecord>) {
    if let Some(record) = record {
        let _ = files.write(record);
    }
}

fn is_same(before: &LogRecord, record: &LogRecord) -> bool {
    let limit = SAME.as_millis() as u64;
    // One of another machine has its number, and was counted there.
    if record.number != 0 {
        return false;
    }
    let of = |one: &LogRecord| LogRecord {
        at: 0,
        number: 0,
        times: 0,
        ..one.clone()
    };
    record.at.saturating_sub(before.at) < limit && of(before) == of(record)
}

fn gap(near: &LogRecord, count: u64) -> LogRecord {
    LogRecord {
        number: 0,
        at: near.at,
        level: LogLevel::Warning,
        part: LogPart::Murmur,
        code: "log.missed".into(),
        text: format!("{count} records are missing here: the disk was too slow"),
        why: String::new(),
        fix: String::new(),
        about: String::new(),
        room: None,
        peer: None,
        times: 1,
    }
}
