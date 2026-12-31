//! Terminals that the page shows. The machine that is opened owns them, and no SSH server
//! takes part. A terminal needs the PIN when it opens and after a pause, and the same yes
//! for the machine as `murmur ssh`.
//!
//! The page asks for what is new and says how much it has. So a broken connection loses
//! nothing, and the program waits while nobody takes what it says.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_core::MachineId;
use murmur_net::NetError;
use murmur_proto::{
    Area, PeerSsh, PeerSshReply, SshProblem, TERMINAL_BYTES, TERMINAL_IDLE_SECONDS, TERMINAL_TYPED,
    TERMINAL_WAIT_MILLIS, TerminalAsk, TerminalReply, TerminalSaid,
};
use tokio::{
    sync::watch,
    time::{Instant, sleep, timeout},
};

use super::{There, pty::Pty, server};
use crate::{
    DaemonError,
    clients::By,
    hub::{Hub, lock},
    human::{self, Shown},
    start::letters,
};

const MAX_OPEN: usize = 2;
/// Output that waits for the page. The program waits too then.
#[cfg(unix)]
pub(super) const MAX_WAITING: usize = 256 * 1024;
const IDLE: Duration = Duration::from_secs(TERMINAL_IDLE_SECONDS as u64);
const LONGEST: Duration = Duration::from_secs(8 * 60 * 60);
const CHECK: Duration = Duration::from_secs(5);
/// Sizes that a program can work with.
const COLUMNS: (u16, u16) = (10, 500);
const ROWS: (u16, u16) = (3, 300);

/// What the program said and the page does not have yet.
#[derive(Default)]
pub(super) struct Said {
    bytes: Vec<u8>,
    /// How many came before these.
    before: u64,
    pub(super) ended: bool,
}

impl Said {
    #[cfg(any(unix, test))]
    pub(super) fn add(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    #[cfg(unix)]
    pub(super) fn is_full(&self) -> bool {
        self.bytes.len() >= MAX_WAITING
    }

    fn end(&self) -> u64 {
        self.before + self.bytes.len() as u64
    }

    /// Forgets what the page has, and gives what follows.
    fn take(&mut self, after: u64) -> TerminalSaid {
        let gone = after.clamp(self.before, self.end()) - self.before;
        self.bytes
            .drain(..usize::try_from(gone).unwrap_or_default());
        self.before += gone;
        let part = &self.bytes[..self.bytes.len().min(TERMINAL_BYTES)];
        let is_last = self.ended && part.len() == self.bytes.len();
        let part = match is_last {
            true => part,
            false => &part[..part.len() - unfinished(part)],
        };
        TerminalSaid {
            text: String::from_utf8_lossy(part).into_owned(),
            next: self.before + part.len() as u64,
            ended: is_last,
            locked: false,
        }
    }
}

/// How many bytes at the end begin a character whose rest has not come.
fn unfinished(bytes: &[u8]) -> usize {
    let tail = &bytes[bytes.len().saturating_sub(3)..];
    let Some(back) = tail.iter().rev().position(|byte| byte & 0xC0 != 0x80) else {
        return 0;
    };
    let needs = match tail[tail.len() - 1 - back] {
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => 1,
    };
    if back + 1 < needs { back + 1 } else { 0 }
}

struct Terminal {
    pty: Pty,
    /// The machine that opened it.
    by: MachineId,
    began: Instant,
    /// When a key came, or the PIN.
    typed: Mutex<Instant>,
    /// When the page asked last.
    seen: Mutex<Instant>,
}

impl Terminal {
    fn is_locked(&self) -> bool {
        lock(&self.typed).elapsed() >= IDLE
    }
}

/// How long the page may be away, and what runs in a terminal first.
struct Setup {
    /// This murmur, see `crate::enter_terminal`. `None` where no terminal can be opened.
    helper: Option<PathBuf>,
    away: Duration,
}

pub(super) struct Terminals {
    setup: Mutex<Setup>,
    open: Mutex<BTreeMap<String, Arc<Terminal>>>,
}

impl Default for Terminals {
    fn default() -> Self {
        Self {
            setup: Mutex::new(Setup {
                helper: None,
                away: Duration::from_secs(60),
            }),
            open: Mutex::default(),
        }
    }
}

impl Terminals {
    pub(super) fn set(&self, helper: Option<PathBuf>, away: Duration) {
        *lock(&self.setup) = Setup { helper, away };
    }

    pub(super) fn close(&self) {
        lock(&self.open).clear();
    }

    fn find(&self, id: &str, by: MachineId) -> Result<Arc<Terminal>, SshProblem> {
        // The last look can be a while ago.
        self.clean();
        let open = lock(&self.open);
        let found = open.get(id).filter(|terminal| terminal.by == by);
        found.cloned().ok_or(SshProblem::TerminalGone)
    }

    /// Ends those that nobody shows any more, and those that are too old.
    fn clean(&self) -> bool {
        let away = lock(&self.setup).away;
        let mut open = lock(&self.open);
        open.retain(|_, one| lock(&one.seen).elapsed() < away && one.began.elapsed() < LONGEST);
        !open.is_empty()
    }
}

/// What the page asks, on its way to the machine of the terminal.
pub(super) async fn show(
    hub: &Arc<Hub>,
    there: &There,
    act: TerminalAsk,
    by: &By,
) -> Result<TerminalReply, DaemonError> {
    if there.is_here(hub) {
        return carry_out(hub, hub.key.id(), act, Shown::Here(by)).await;
    }
    let needs_pin = act.needs_pin();
    let ask = PeerSsh::Terminal(act);
    let reply = match needs_pin {
        true => there.prove(hub, ask, by).await?,
        false => there.ask(hub, ask).await?,
    };
    match reply {
        PeerSshReply::Terminal(reply) => Ok(reply),
        _ => Err(NetError::Incompatible.into()),
    }
}

/// Carries out what the page of machine `by` asks for.
pub(super) async fn carry_out(
    hub: &Arc<Hub>,
    by: MachineId,
    ask: TerminalAsk,
    shown: Shown<'_>,
) -> Result<TerminalReply, DaemonError> {
    let terminals = &hub.fleet.ssh.terminals;
    if let TerminalAsk::Close { id } = &ask {
        // That needs no yes.
        if terminals.find(id, by).is_ok() {
            lock(&terminals.open).remove(id);
        }
        return Ok(TerminalReply::Done);
    }
    human::require(hub, Area::Ssh).inspect_err(|_| terminals.close())?;
    if ask.needs_pin() {
        human::decides(hub, Area::Ssh, &shown).await?;
        // It may have ended meanwhile.
        human::require(hub, Area::Ssh)?;
    }
    Ok(match ask {
        TerminalAsk::Open { columns, rows } => open(hub, by, (columns, rows)).await?,
        TerminalAsk::Read { id, after, wait_ms } => {
            let terminal = terminals.find(&id, by)?;
            let said = read(&terminal, after, wait_ms).await;
            if said.ended && said.text.is_empty() {
                lock(&terminals.open).remove(&id);
            }
            TerminalReply::Said(said)
        }
        TerminalAsk::Write { id, text } => {
            let terminal = terminals.find(&id, by)?;
            if terminal.is_locked() {
                return Err(SshProblem::TerminalLocked.into());
            }
            if text.len() > TERMINAL_TYPED {
                return Err(SshProblem::Failed("that is too much at once".into()).into());
            }
            *lock(&terminal.typed) = Instant::now();
            terminal.pty.write(text.into_bytes())?;
            TerminalReply::Done
        }
        TerminalAsk::Size { id, columns, rows } => {
            terminals.find(&id, by)?.pty.resize(fit((columns, rows)));
            TerminalReply::Done
        }
        TerminalAsk::Renew { id } => {
            *lock(&terminals.find(&id, by)?.typed) = Instant::now();
            TerminalReply::Done
        }
        TerminalAsk::Close { .. } => TerminalReply::Done,
    })
}

fn fit((columns, rows): (u16, u16)) -> (u16, u16) {
    (
        columns.clamp(COLUMNS.0, COLUMNS.1),
        rows.clamp(ROWS.0, ROWS.1),
    )
}

async fn open(
    hub: &Arc<Hub>,
    by: MachineId,
    size: (u16, u16),
) -> Result<TerminalReply, DaemonError> {
    let terminals = &hub.fleet.ssh.terminals;
    let helper = lock(&terminals.setup).helper.clone();
    let none = || SshProblem::NoTerminal(std::env::consts::OS.into());
    let helper = helper.ok_or_else(none)?;
    let user = server::user().await.unwrap_or_default();
    terminals.clean();
    if lock(&terminals.open).len() >= MAX_OPEN {
        return Err(SshProblem::TerminalsFull.into());
    }
    let home = hub.fleet.ssh.place().map(|place| place.home);
    let pty = Pty::open(&helper, home.as_deref(), fit(size))?;
    let id = letters::<32>()?;
    let now = Instant::now();
    let terminal = Terminal {
        pty,
        by,
        began: now,
        typed: Mutex::new(now),
        seen: Mutex::new(now),
    };
    let is_first = {
        let mut open = lock(&terminals.open);
        if open.len() >= MAX_OPEN {
            return Err(SshProblem::TerminalsFull.into());
        }
        open.insert(id.clone(), terminal.into());
        open.len() == 1
    };
    if is_first {
        let hub = hub.clone();
        tokio::spawn(async move {
            while hub.fleet.ssh.terminals.clean() {
                let away = lock(&hub.fleet.ssh.terminals.setup).away;
                sleep(CHECK.min(away)).await;
            }
        });
    }
    Ok(TerminalReply::Opened { id, user })
}

async fn read(terminal: &Terminal, after: u64, wait_ms: u32) -> TerminalSaid {
    *lock(&terminal.seen) = Instant::now();
    let wait = Duration::from_millis(wait_ms.min(TERMINAL_WAIT_MILLIS).into());
    let mut turn: watch::Receiver<()> = terminal.pty.news();
    let news = async {
        loop {
            turn.borrow_and_update();
            let said = terminal.pty.said(|said| said.take(after));
            if !said.text.is_empty() || said.ended || turn.changed().await.is_err() {
                return said;
            }
        }
    };
    let found = timeout(wait, news).await;
    let mut said = found.unwrap_or_else(|_| terminal.pty.said(|said| said.take(after)));
    *lock(&terminal.seen) = Instant::now();
    said.locked = terminal.is_locked();
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_is_never_cut_and_nothing_is_lost() {
        let mut said = Said::default();
        said.add("a€".as_bytes());
        said.bytes.pop();
        let first = said.take(0);
        assert_eq!((first.text.as_str(), first.next), ("a", 1));
        // The answer did not arrive, so the page asks for the same again.
        assert_eq!(said.take(0).text, "a");
        said.add(&"€".as_bytes()[2..]);
        assert_eq!(said.take(1).text, "€");
        assert_eq!(said.take(4), said.take(99));
        said.add(&[0xE2]);
        said.ended = true;
        let last = said.take(4);
        assert_eq!((last.text.as_str(), last.ended), ("\u{fffd}", true));
    }

    #[test]
    fn much_comes_in_parts() {
        let mut said = Said::default();
        said.add(&vec![b'x'; TERMINAL_BYTES + 5]);
        said.ended = true;
        let first = said.take(0);
        assert!(!first.ended && first.text.len() == TERMINAL_BYTES);
        let last = said.take(first.next);
        assert!(last.ended && last.text.len() == 5);
    }
}
