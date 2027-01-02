use std::sync::Mutex;

use murmur_core::{Label, MachineId, Policy, Timestamp};
use murmur_proto::{
    AgentInfo, AgentStatus, Direction, EntryId, Event, Failure, Item, MachineInfo, Message, Moving,
    Sender, Transfer,
};

use super::*;
use crate::bar::Bar;

mod cards;
mod dialogs;
mod hidden;
mod roles;
mod twins;

/// What the test channels were told, and whether they work.
#[derive(Default)]
struct Log {
    badge: Vec<String>,
    system: Vec<Notice>,
    closed: Vec<Subject>,
    badge_fails: bool,
    system_fails: bool,
    dunst_paused: bool,
    progress: Vec<Option<String>>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Log>>);

impl Fake {
    fn log(&self) -> std::sync::MutexGuard<'_, Log> {
        self.0.lock().unwrap()
    }
    fn badge(&self, text: String) -> Result<(), Missed> {
        self.check_badge()?;
        self.log().badge.push(text);
        Ok(())
    }
    fn check_badge(&self) -> Result<(), Missed> {
        if self.log().badge_fails {
            return Err(Missed::new("broken", "repair it"));
        }
        Ok(())
    }
    fn check_system(&self) -> Result<(), DesktopError> {
        if self.log().system_fails {
            return Err(DesktopError::Notifications("nobody answers".into()));
        }
        Ok(())
    }
}

impl BadgeChannel for Fake {
    fn moved(&mut self, transfer: &Transfer) -> Result<(), Missed> {
        self.badge(transfer.machine.to_string())
    }
    fn approval(&mut self, machine: &Label) -> Result<(), Missed> {
        self.badge(format!("approve {machine}"))
    }
    fn hide(&mut self) {}
    fn check(&mut self) -> Result<(), Missed> {
        self.check_badge()
    }
}

impl SystemChannel for Fake {
    fn send(&mut self, notice: &Notice, _: Popups) -> Result<(), DesktopError> {
        self.check_system()?;
        self.log().system.push(notice.clone());
        Ok(())
    }
    fn progress(&mut self, words: Option<(&str, &str)>) {
        let words = words.map(|(title, _)| title.to_owned());
        self.log().progress.push(words);
    }
    fn close(&mut self, subject: Subject) {
        self.log().closed.push(subject);
    }
    fn check(&mut self) -> Result<(), DesktopError> {
        self.check_system()
    }
    fn is_paused(&mut self) -> bool {
        self.log().dunst_paused
    }
}

struct Setup {
    fake: Fake,
    notifier: Notifier,
    folder: tempfile::TempDir,
}

fn setup() -> Setup {
    let folder = tempfile::tempdir().unwrap();
    let fake = Fake::default();
    let notifier = Notifier::with(
        Box::new(fake.clone()),
        Box::new(fake.clone()),
        Cards::new(None, None, Arc::new(|_| {}), None),
        CursorMode::All,
        folder.path(),
    );
    Setup {
        fake,
        notifier,
        folder,
    }
}

fn moved(what: Moving, done: u64) -> Activity {
    Activity::Moved(transfer(what, done))
}

fn transfer(what: Moving, done: u64) -> Transfer {
    Transfer {
        picture: None,
        set: None,
        cancelled: false,
        why: None,
        id: 1,
        direction: Direction::Receiving,
        what,
        machine: "laptop".parse().unwrap(),
        name: "a\u{202e}\n.pdf".into(),
        done,
        total: 10,
        failed: false,
    }
}

const ID: EntryId = EntryId {
    author: MachineId([1; 32]),
    sequence: 7,
};

fn item() -> Item {
    Item {
        id: ID,
        machine: "laptop".parse().unwrap(),
        timestamp: Timestamp::default(),
        event: Event::Message(Message {
            from: Sender::Agent("builder".parse().unwrap()),
            to: "reviewer@old-name".parse().unwrap(),
            machine: MachineId([2; 32]),
            group: None,
            text: "please\x1b[2J look <b>here</b>".into(),
            attachments: Vec::new(),
            reply_to: None,
            hops: 0,
        }),
        state: None,
        reason: None,
        other_human: None,
        by_murmur: false,
        taken_back: false,
        by_guest: None,
    }
}

fn machine(id: u8, name: &str, agent: &str, title: &str) -> MachineInfo {
    MachineInfo {
        id: MachineId([id; 32]),
        name: name.parse().unwrap(),
        is_this: id == 2,
        online: true,
        round_trip_micros: None,
        queued: 0,
        agents: vec![AgentInfo {
            name: agent.parse().unwrap(),
            title: title.into(),
            status: AgentStatus::Idle,
            policy: Policy::resolve(None, None),
            folder: String::new(),
            activity: String::new(),
            since: 0,
            hue: None,
        }],
        facts: None,
        human: None,
        is_foreign: false,
    }
}

fn status() -> Status {
    Status {
        version: "1".into(),
        room: Some("home".parse().unwrap()),
        machines: vec![
            machine(1, "laptop", "builder", "Fix\nlogin"),
            machine(2, "station", "reviewer", ""),
        ],
        teams: [],
        settings: Default::default(),
        approvals: Vec::new(),
        transfers: Vec::new(),
        web: None,
        phones: Vec::new(),
        devices: Vec::new(),
        pin_set: false,
        problems: Vec::new(),
        lead: None,
        questions: vec![],
        popups: Default::default(),
        fast_sending: false,
        net: None,
        visits: Vec::new(),
        rooms: Vec::new(),
        humans: vec![],
        invitations: vec![],
        paste: None,
        roles: murmur_proto::Roles::default(),
        dialogs: Vec::new(),
        ..Status::default()
    }
}

#[test]
fn falls_back_in_order() {
    let mut s = setup();
    let done = moved(Moving::File, 10);
    assert_eq!(s.notifier.notify(&done).unwrap(), [Channel::CursorBadge]);
    s.fake.log().badge_fails = true;
    let used = s.notifier.notify(&done).unwrap();
    assert_eq!(used, [Channel::SystemNotification]);
    assert_eq!(s.fake.log().system[0].title, "Received a .pdf from laptop");
    s.fake.log().system_fails = true;
    assert_eq!(s.notifier.notify(&done).unwrap(), [Channel::NextCommand]);
    // Once a status bar has been drawn, it comes first.
    let bar = Bar::new(Some(&status()), s.folder.path());
    assert_eq!(bar.full_text, "murmur 1/1 online");
    assert_eq!(s.notifier.notify(&done).unwrap(), [Channel::StatusBar]);
    let bar = Bar::new(Some(&status()), s.folder.path());
    assert!(bar.full_text.ends_with("· Received a .pdf from laptop"));

    let lines = take_pending(s.folder.path()).unwrap();
    assert_eq!(lines, ["Received a .pdf from laptop"]);
    assert!(take_pending(s.folder.path()).unwrap().is_empty());
}

#[test]
fn progress_goes_only_to_the_badge() {
    let mut s = setup();
    s.fake.log().badge_fails = true;
    assert!(
        s.notifier
            .notify(&moved(Moving::File, 5))
            .unwrap()
            .is_empty()
    );
    assert!(s.fake.log().system.is_empty());
}

#[test]
fn approvals_always_use_a_system_notification() {
    let mut s = setup();
    s.notifier.set_status(&status());
    let approval = Activity::ApprovalNeeded(item());
    let both = [Channel::CursorBadge, Channel::SystemNotification];
    assert_eq!(s.notifier.notify(&approval).unwrap(), both);
    let notice = s.fake.log().system[0].clone();
    // The title of the sender, the name of the receiver, and its machine as it
    // is called now.
    assert_eq!(
        notice.title,
        "Allow Fix login on laptop to message reviewer on station?"
    );
    let (text, how) = notice.body.split_once('\n').unwrap();
    assert_eq!(text, "please [2J look <b>here</b>");
    assert!(how.contains("Not delivered yet"));
    assert_eq!(notice.approval, Some(Subject::Message(ID)));
    assert_eq!(s.fake.log().badge, ["approve laptop"]);

    s.notifier.set_paused(true);
    let used = s.notifier.notify(&approval).unwrap();
    assert_eq!(used, [Channel::SystemNotification]);

    // Without the service, it is kept, but not what the message says.
    s.fake.log().system_fails = true;
    let used = s.notifier.notify(&approval).unwrap();
    assert_eq!(used, [Channel::NextCommand]);
    let lines = take_pending(s.folder.path()).unwrap();
    assert!(!lines[0].contains("please"), "{lines:?}");

    s.notifier.answered(Subject::Message(ID));
    assert_eq!(s.fake.log().closed, [Subject::Message(ID)]);
}

#[test]
fn popups_can_be_turned_off_or_get_buttons() {
    let mut s = setup();
    let approval = Activity::ApprovalNeeded(item());
    for (popups, count, how) in [
        (Popups::Simple, 1, "Click to answer it in murmur."),
        (Popups::Buttons, 2, "Allow or deny it here or in murmur."),
        (Popups::Off, 2, "Allow or deny it here or in murmur."),
    ] {
        let status = Status { popups, ..status() };
        s.notifier.set_status(&status);
        let used = s.notifier.notify(&approval).unwrap();
        // It is never lost.
        let last = match popups {
            Popups::Off => Channel::NextCommand,
            _ => Channel::SystemNotification,
        };
        assert_eq!(used, [Channel::CursorBadge, last]);
        assert_eq!(s.fake.log().system.len(), count);
        assert!(s.fake.log().system[count - 1].body.ends_with(how));
    }
    let report = s.notifier.report();
    assert!(report[1].fix.contains("murmur config set notifications"));
}

#[test]
fn pausing_is_respected() {
    let mut s = setup();
    s.fake.log().dunst_paused = true;
    let used = s.notifier.notify(&moved(Moving::Clip, 10)).unwrap();
    assert_eq!(used, [Channel::NextCommand]);
    assert!(s.fake.log().badge.is_empty() && s.fake.log().system.is_empty());
}

#[test]
fn the_badge_can_be_limited() {
    for (mode, badges) in [("off", 0), ("files", 1), ("clips", 1), ("all", 3)] {
        let mut s = setup();
        s.notifier.set_cursor(mode.parse().unwrap());
        for what in [Moving::Message, Moving::Clip, Moving::File] {
            s.notifier.notify(&moved(what, 10)).unwrap();
        }
        assert_eq!(s.fake.log().badge.len(), badges, "{mode}");
        assert_eq!(s.fake.log().system.len(), 3 - badges, "{mode}");
    }
    assert!("some".parse::<CursorMode>().is_err());
}

#[test]
fn a_repeated_problem_is_told_once() {
    let mut s = setup();
    let problem = Activity::Problem(Failure::from(&DesktopError::ClipboardTimeout));
    for _ in 0..3 {
        s.notifier.notify(&problem).unwrap();
    }
    assert_eq!(s.fake.log().system.len(), 1);
}

#[test]
fn doctor_learns_what_works_and_why_not() {
    let mut s = setup();
    s.fake.log().badge_fails = true;
    let report = s.notifier.report();
    let works: Vec<_> = report.iter().map(|r| (r.works, r.active)).collect();
    assert_eq!(
        works,
        [
            (false, false),
            (false, false),
            (true, true),
            (false, false),
            (true, false)
        ]
    );
    assert_eq!((&*report[0].why, &*report[0].fix), ("broken", "repair it"));
    assert!(report.iter().all(|r| r.works == r.why.is_empty()));
    s.fake.log().dunst_paused = true;
    let report = s.notifier.report();
    assert!(report[2].why.contains("paused") && report[4].active);
}

#[test]
fn old_notices_are_dropped() {
    let s = setup();
    let pending = Pending::new(s.folder.path());
    for number in 0..50 {
        pending.add(&format!("line {number}\nforged")).unwrap();
    }
    let lines = pending.take().unwrap();
    assert_eq!(lines.len(), 20);
    assert_eq!(lines[19], "line 49 forged");
}

#[test]
fn the_bar_shows_what_matters_first() {
    let folder = tempfile::tempdir().unwrap();
    let show = |status: Option<&Status>| Bar::new(status, folder.path());
    let mut status = status();
    status.transfers = vec![transfer(Moving::File, 4), transfer(Moving::File, 10)];
    let bar = show(Some(&status));
    assert_eq!(bar.text(), "murmur 1/1 online · ↓ laptop 40%");
    status.approvals = vec![item()];
    let bar = show(Some(&status));
    assert_eq!(
        bar.json(),
        r##"{"full_text":"murmur 1 to approve · 1/1 online · ↓ laptop 40%","short_text":"1 to approve","color":"#e9be6e"}"##
    );
    assert_eq!(bar.text().lines().nth(1), Some("#e9be6e"));
    status.room = None;
    assert_eq!(show(Some(&status)).full_text, "murmur not set up");
    assert_eq!(show(None).full_text, "murmur stopped");
}
