//! What goes into murmur's own log. It never has the text of messages, what was copied, or a
//! secret, see `murmur_log`.

use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_log::{Limits, Log, RUN, Wanted, is_critical};
use murmur_proto::{
    Activity, Attachment, Direction, Failure, LogLevel, LogPart, LogRecord, LogWanted, MAX_LOG,
    NetId, Transfer,
};

use crate::{
    DaemonError,
    hub::{Hub, lock, now},
    own,
};

mod copies;
mod read;

pub(crate) use self::{
    copies::{keep, run, send_last},
    read::reply,
};

/// Beside what belongs to the rooms, since it is about the whole machine.
const FOLDER: &str = "log";
/// Less than a frame between machines can have.
const MAX_BYTES: usize = 700_000;
/// The names and numbers of a record, and the room that JSON needs.
const RECORD: usize = 250;
const STARTED: &str = "run:started";
const STOPPED: &str = "run:stopped";

/// Outlives a house, which is opened again on another net.
#[derive(Clone, Default)]
pub(crate) struct Journal {
    /// `None` if its files cannot be opened. murmur works without it.
    log: Option<Log>,
    home: Option<String>,
    /// The net of the last record about it.
    net: Arc<Mutex<Option<Option<NetId>>>>,
    copies: Arc<copies::Copies>,
}

impl Journal {
    /// The second value says why there is no log, if there is none.
    pub(crate) fn open(folder: &Path) -> (Self, Option<DaemonError>) {
        let (log, problem) = match Log::open(&folder.join(FOLDER), Limits::default()) {
            Ok(log) => (Some(log), None),
            Err(error) => (None, Some(error.into())),
        };
        let home = std::env::home_dir().and_then(|home| Some(home.to_str()?.to_owned()));
        let journal = Self {
            log,
            home: home.filter(|home| home.len() > 1),
            net: Arc::default(),
            copies: Arc::new(copies::Copies::new(folder)),
        };
        (journal, problem)
    }

    pub(crate) fn write(&self, mut record: LogRecord) {
        let Some(log) = &self.log else { return };
        if let Some(home) = &self.home {
            record.text = record.text.replace(home, "~");
        }
        let is_critical = is_critical(&record);
        log.write(record);
        if is_critical {
            self.copies.news.notify_one();
        }
    }

    /// Says too if murmur had no time to stop the last time.
    pub(crate) fn started(&self, version: &str) {
        let Some(log) = &self.log else { return };
        let last = log.read(&Wanted {
            parts: vec![LogPart::Murmur],
            text: RUN.into(),
            limit: 1,
            ..Wanted::default()
        });
        let last = last.unwrap_or_default().pop();
        if last.is_some_and(|last| last.about != STOPPED) {
            let text = "murmur ended without a stop the last time: it or the computer failed";
            self.write(record(LogLevel::Warning, LogPart::Murmur, text.into()));
        }
        let text = format!("murmur {version} started");
        let started = record(LogLevel::Info, LogPart::Murmur, text);
        self.write(started.about(STARTED));
    }

    /// Written before the connections end, so that the others hear of it.
    pub(crate) fn stopped(&self) {
        let stopped = record(LogLevel::Info, LogPart::Murmur, "murmur stopped".into());
        self.write(stopped.about(STOPPED));
        if let Some(log) = &self.log {
            log.flush();
        }
    }

    /// The newest that fit, oldest first, and no more than one answer can carry.
    pub(crate) fn read(&self, wanted: LogWanted) -> Result<Vec<LogRecord>, DaemonError> {
        let Some(log) = &self.log else {
            return Ok(Vec::new());
        };
        let wanted = self::wanted(wanted);
        let mut records = tokio::task::block_in_place(|| log.read(&wanted))?;
        let extra = records.len() - fits(records.iter().rev());
        Ok(records.split_off(extra))
    }

    /// Each room looks at the net of this machine, but it is only one.
    pub(crate) fn net(&self, net: Option<&NetId>) {
        let before = lock(&self.net).replace(net.cloned());
        if before.as_ref().map(Option::as_ref) == Some(net) {
            return;
        }
        let text = match net {
            Some(net) => format!("This machine is on the net {} now", net.tailnet),
            None => "This machine is on no net now".into(),
        };
        self.write(record(LogLevel::Info, LogPart::Nets, text));
    }
}

fn wanted(wanted: LogWanted) -> Wanted {
    Wanted {
        parts: wanted.parts,
        level: wanted.level,
        since: wanted.since,
        after: 0,
        text: wanted.text,
        critical: false,
        limit: wanted.limit.min(MAX_LOG),
    }
}

/// How many of them one answer can carry.
fn fits<'a>(records: impl Iterator<Item = &'a LogRecord>) -> usize {
    let mut room = MAX_BYTES;
    let fit = records.take_while(|record| {
        let size = record.text.len() + record.about.len() + RECORD;
        room = room.saturating_sub(size);
        room > 0
    });
    fit.count()
}

pub(crate) fn record(level: LogLevel, part: LogPart, text: String) -> LogRecord {
    LogRecord {
        number: 0,
        at: now(),
        level,
        part,
        code: String::new(),
        text,
        about: String::new(),
        room: None,
        peer: None,
        times: 1,
    }
}

/// What failed, and why.
pub(crate) fn fault(failure: &Failure) -> LogRecord {
    let text = match failure.why.is_empty() {
        true => failure.message.clone(),
        false => format!("{}: {}", failure.message, failure.why),
    };
    let part = part_of(&failure.code);
    // These pass by themselves, or the Human was asked to look.
    let level = match part {
        LogPart::Connections | LogPart::Nets | LogPart::Machine => LogLevel::Warning,
        _ => LogLevel::Error,
    };
    LogRecord {
        code: failure.code.clone(),
        ..record(level, part, text)
    }
}

/// By what the code begins with, which names the crate or the subject.
fn part_of(code: &str) -> LogPart {
    match code.split('.').next().unwrap_or_default() {
        "net" | "daemon" => LogPart::Connections,
        "tailnet" => LogPart::Nets,
        "file" | "store" => LogPart::Files,
        "clipboard" => LogPart::Clipboard,
        "message" | "approval" | "question" | "route" | "dialog" => LogPart::Messages,
        "agent" | "subagent" | "role" | "start" | "work" | "main" => LogPart::Agents,
        "plane" | "task" | "project" => LogPart::Tasks,
        "room" | "human" | "share" | "group" | "invitation" => LogPart::Rooms,
        "login" | "password" | "pin" | "pair" | "proof" | "defaults" => LogPart::Login,
        "web" | "phone" | "window" | "ui" => LogPart::Screens,
        "sound" | "notify" => LogPart::Notices,
        "update" => LogPart::Update,
        "machine" | "ssh" | "control" => LogPart::Machine,
        _ => LogPart::Murmur,
    }
}

impl Hub {
    /// Writes it into the log as something of this room.
    pub(crate) fn log(&self, mut record: LogRecord) {
        // The group of the own machines is no room for the Human.
        let room = self.room().filter(|_| !own::is_group(self));
        record.room = room.map(|(_, name)| name.to_string());
        self.fleet.journal.write(record);
    }

    pub(crate) fn problem(&self, error: &DaemonError) {
        let failure = Failure::from(error);
        self.log(fault(&failure));
        self.tell(Activity::Problem(failure));
    }

    /// Records a transfer's progress, and forgets it once it has ended.
    pub(crate) fn moved(&self, transfer: Transfer) {
        if transfer.failed || transfer.done >= transfer.total {
            lock(&self.transfers).remove(&transfer.id);
        } else {
            lock(&self.transfers).insert(transfer.id, transfer.clone());
        }
        self.tell(Activity::Moved(transfer));
    }

    /// `began` is when its greeting was heard, if that worked.
    pub(crate) fn log_end(&self, peer: MachineId, began: Duration, error: Option<&DaemonError>) {
        let why = error.map(Failure::from);
        let mut text = format!("The connection ended after {}", span(began));
        if let Some(why) = &why {
            text += &format!(": {}", why.message);
        }
        self.log(LogRecord {
            code: why.map(|why| why.code).unwrap_or_default(),
            peer: self.machine_name(peer),
            ..record(LogLevel::Info, LogPart::Connections, text)
        });
    }
}

/// The records of one file on its way. Both machines write the same hash.
pub(crate) struct Carried {
    hash: String,
    began: Instant,
    /// What was there from an earlier try.
    from: u64,
}

impl Carried {
    pub(crate) fn begin(hub: &Hub, transfer: &Transfer, file: &Attachment) -> Self {
        let it = Self {
            hash: crate::house::hex(&file.hash[..8]),
            began: Instant::now(),
            from: transfer.done,
        };
        let size = bytes(transfer.total);
        let word = match (transfer.direction, it.from) {
            (Direction::Receiving, 0) => format!("Gets {} ({size})", transfer.name),
            (Direction::Sending, 0) => format!("Sends {} ({size})", transfer.name),
            (_, from) => format!(
                "Goes on with {} ({size}) from {}",
                transfer.name,
                percent(from, transfer.total)
            ),
        };
        it.write(
            hub,
            transfer,
            record(LogLevel::Detail, LogPart::Files, word),
        );
        it
    }

    pub(crate) fn end(&self, hub: &Hub, transfer: &Transfer) {
        let name = &transfer.name;
        let at = percent(transfer.done, transfer.total);
        let ended = match &transfer.why {
            _ if transfer.cancelled => {
                let text = format!("{name} was stopped at {at}");
                record(LogLevel::Info, LogPart::Files, text)
            }
            Some(why) => LogRecord {
                part: LogPart::Files,
                text: format!("{name} stopped at {at}. {}", fault(why).text),
                ..fault(why)
            },
            None => {
                let word = match transfer.direction {
                    Direction::Receiving => "arrived",
                    Direction::Sending => "was sent",
                };
                let moved = bytes(transfer.total.saturating_sub(self.from));
                let took = span(self.began.elapsed());
                let text = format!("{name} {word}: {moved} in {took}");
                record(LogLevel::Info, LogPart::Files, text)
            }
        };
        self.write(hub, transfer, ended);
    }

    fn write(&self, hub: &Hub, transfer: &Transfer, mut record: LogRecord) {
        record.peer = Some(transfer.machine.clone());
        hub.log(record.about(&self.hash));
    }
}

pub(crate) fn connected(peer: Option<Label>, dialled: bool) -> LogRecord {
    let text = match dialled {
        true => "Connected. This machine called",
        false => "Connected. The other machine called",
    };
    LogRecord {
        peer,
        ..record(LogLevel::Info, LogPart::Connections, text.into())
    }
}

fn percent(done: u64, total: u64) -> String {
    let share = u128::from(done) * 100 / u128::from(total.max(1));
    format!("{share}%")
}

fn bytes(count: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    let mut size = count as f64;
    let mut unit = "bytes";
    for next in UNITS {
        if size < 1000.0 {
            break;
        }
        (size, unit) = (size / 1000.0, next);
    }
    match unit {
        "bytes" => format!("{count} bytes"),
        _ => format!("{size:.1} {unit}"),
    }
}

fn span(time: Duration) -> String {
    match time.as_secs() {
        0 => format!("{} ms", time.as_millis()),
        seconds @ 1..120 => format!("{seconds} s"),
        seconds @ 120..7200 => format!("{} min", seconds / 60),
        seconds => format!("{} h", seconds / 3600),
    }
}

#[cfg(test)]
mod tests;
