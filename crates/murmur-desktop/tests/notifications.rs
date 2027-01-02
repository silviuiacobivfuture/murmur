//! System notifications against a test service on a private D-Bus, so that
//! nothing appears on the desktop of whoever runs this.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    collections::HashMap,
    process::Command,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use murmur_core::{MachineId, Popups, Timestamp};
use murmur_desktop::notify::{Channel, CursorMode, Decision, Notifier, Options, Subject};
use murmur_proto::{Activity, EntryId, Event, Item, Message, Sender, Status};
use zbus::{Connection, OwnedVariant, block_on, connection};

const PRIVATE: &str = "MURMUR_TEST_PRIVATE_BUS";
const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

const BUS: &str = r#"<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>"#;

#[derive(Debug, Clone)]
struct Shown {
    title: String,
    body: String,
    actions: Vec<String>,
    timeout: i32,
}

#[derive(Default)]
struct Log {
    shown: Vec<Shown>,
    closed: Vec<u32>,
    paused: bool,
    is_dunst: bool,
}

struct Service(Arc<Mutex<Log>>);

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Service {
    fn get_server_information(&self) -> (String, String, String, String) {
        let name = if self.0.lock().unwrap().is_dunst {
            "dunst"
        } else {
            "test"
        };
        (name.into(), "".into(), "1".into(), "1.2".into())
    }

    fn get_capabilities(&self) -> Vec<String> {
        ["actions", "body", "body-markup"].map(String::from).into()
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        _app: String,
        _replaces: u32,
        _icon: String,
        title: String,
        body: String,
        actions: Vec<String>,
        _hints: HashMap<String, OwnedVariant>,
        timeout: i32,
    ) -> u32 {
        let mut log = self.0.lock().unwrap();
        log.shown.push(Shown {
            title,
            body,
            actions,
            timeout,
        });
        log.shown.len() as u32
    }

    fn close_notification(&self, id: u32) {
        self.0.lock().unwrap().closed.push(id);
    }
}

struct Dunst(Arc<Mutex<Log>>);

#[zbus::interface(name = "org.dunstproject.cmd0")]
impl Dunst {
    #[zbus(property, name = "paused")]
    fn paused(&self) -> bool {
        self.0.lock().unwrap().paused
    }
}

fn approval(sequence: u64) -> (EntryId, Activity) {
    let id = EntryId {
        author: MachineId([1; 32]),
        sequence,
    };
    let message = Message {
        from: Sender::Agent("builder".parse().unwrap()),
        to: "reviewer@station".parse().unwrap(),
        machine: MachineId([2; 32]),
        group: None,
        text: "is <b>this</b> & that ok?".into(),
        attachments: Vec::new(),
        reply_to: None,
        hops: 0,
    };
    let item = Item {
        id,
        machine: "laptop".parse().unwrap(),
        timestamp: Timestamp::default(),
        event: Event::Message(message),
        state: None,
        reason: None,
        other_human: None,
        by_murmur: false,
        taken_back: false,
        by_guest: None,
    };
    (id, Activity::ApprovalNeeded(item))
}

fn click(connection: &Connection, id: u32, action: &str) {
    let signal = (id, action);
    let nobody = None::<&str>;
    block_on(connection.emit_signal(nobody, PATH, SERVICE, "ActionInvoked", &signal)).unwrap();
}

#[test]
fn approvals_are_asked_answered_and_withdrawn() {
    if std::env::var_os(PRIVATE).is_none() {
        // Runs this same test again inside a bus of its own, which cannot start
        // the real notification service.
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("bus.conf");
        std::fs::write(&config, BUS).unwrap();
        let status = Command::new("dbus-run-session")
            .arg("--config-file")
            .arg(&config)
            .arg("--")
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", "approvals_are_asked_answered_and_withdrawn"])
            .arg("--nocapture")
            .env_remove("DISPLAY")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env(PRIVATE, "1")
            .status();
        match status {
            Ok(status) => assert!(status.success()),
            Err(_) => eprintln!("dbus-run-session is missing, so this was not tested"),
        }
        return;
    }

    let folder = tempfile::tempdir().unwrap();
    let (answers, answered) = mpsc::channel::<Decision>();
    let options = Options {
        cards: None,
        display: Some("127.0.0.1:59".into()),
        cursor: CursorMode::All,
        folder: folder.path().into(),
        window: None,
    };
    let mut notifier = Notifier::new(options, move |decision| {
        let _ = answers.send(decision);
    });

    let log = Arc::new(Mutex::new(Log::default()));
    let service = block_on(async {
        connection::Builder::session()
            .serve_at(PATH, Service(log.clone()))
            .serve_at(PATH, Dunst(log.clone()))
            .name(SERVICE)
            .build()
            .await
    })
    .unwrap();

    let choose = |popups| Status {
        popups,
        ..Status::default()
    };
    notifier.set_status(&choose(Popups::Buttons));
    let system = [Channel::SystemNotification];
    let (first, activity) = approval(1);
    assert_eq!(notifier.notify(&activity).unwrap(), system);
    let shown = log.lock().unwrap().shown[0].clone();
    assert_eq!(
        shown.title,
        "Allow builder on laptop to message reviewer on station?"
    );
    let text = shown.body.lines().next().unwrap();
    assert_eq!(text, "is &lt;b&gt;this&lt;/b&gt; &amp; that ok?");
    assert_eq!(shown.actions, ["allow", "Allow", "deny", "Deny"]);
    assert_eq!(shown.timeout, 15_000);

    let wait = Duration::from_secs(3);
    // An answer to somebody else's notification is not ours.
    click(&service, 99, "allow");
    click(&service, 1, "allow");
    let decision = answered.recv_timeout(wait).unwrap();
    assert_eq!(
        (decision.subject, decision.allow),
        (Subject::Message(first), true)
    );

    let (second, activity) = approval(2);
    notifier.notify(&activity).unwrap();
    click(&service, 2, "deny");
    let decision = answered.recv_timeout(wait).unwrap();
    assert_eq!(
        (decision.subject, decision.allow),
        (Subject::Message(second), false)
    );

    // Answered elsewhere: it is withdrawn, and a late click does nothing.
    let (third, activity) = approval(3);
    notifier.notify(&activity).unwrap();
    notifier.answered(Subject::Message(third));
    assert_eq!(log.lock().unwrap().closed, [3]);
    click(&service, 3, "allow");
    assert!(answered.recv_timeout(Duration::from_millis(300)).is_err());

    let report = notifier.report();
    // The pointer, the cards of murmur, and then those of the system.
    assert!(
        !report[0].works && !report[1].works && report[2].active,
        "{report:?}"
    );
    log.lock().unwrap().paused = true;
    let report = notifier.report();
    assert!(report[2].why.contains("paused"), "{report:?}");

    // Simple ones only open the window, also in dunst, which would show a menu
    // for buttons.
    {
        let mut log = log.lock().unwrap();
        log.paused = false;
        log.is_dunst = true;
    }
    let (opens, opened) = mpsc::channel();
    let options = Options {
        cards: None,
        display: Some("127.0.0.1:59".into()),
        cursor: CursorMode::All,
        folder: folder.path().into(),
        window: Some(Arc::new(move || opens.send(()).unwrap())),
    };
    let mut dunst = Notifier::new(options, |_| panic!("nothing was decided"));
    dunst.notify(&approval(5).1).unwrap();
    let (number, shown) = {
        let log = log.lock().unwrap();
        (log.shown.len() as u32, log.shown.last().unwrap().clone())
    };
    assert_eq!(shown.actions, ["default", "Open murmur"]);
    click(&service, 99, "default");
    assert!(opened.recv_timeout(Duration::from_millis(300)).is_err());
    click(&service, number, "default");
    opened.recv_timeout(wait).unwrap();

    dunst.set_status(&choose(Popups::Buttons));
    dunst.notify(&approval(6).1).unwrap();
    let actions = log.lock().unwrap().shown.last().unwrap().actions.clone();
    assert_eq!(actions, ["allow", "Allow", "deny", "Deny"]);
    dunst.set_status(&choose(Popups::Off));
    let count = log.lock().unwrap().shown.len();
    assert_eq!(
        dunst.notify(&approval(7).1).unwrap(),
        [Channel::NextCommand]
    );
    assert_eq!(log.lock().unwrap().shown.len(), count);

    // The service is gone: said clearly, and the request is not lost.
    block_on(service.close()).unwrap();
    let (_, activity) = approval(4);
    assert_eq!(notifier.notify(&activity).unwrap(), [Channel::NextCommand]);
    let report = notifier.report();
    assert!(!report[2].works && report[4].active, "{report:?}");
    eprintln!("without a service: {} / {}", report[2].why, report[2].fix);
}
