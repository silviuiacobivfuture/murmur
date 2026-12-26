//! Hotkeys through a stand-in for the desktop's portal, on a private D-Bus.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    collections::HashMap,
    process::Command,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use murmur_desktop::hotkeys::{Action, Hotkeys, portal};
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Variant, block_on, connection};

const PRIVATE: &str = "MURMUR_TEST_PRIVATE_BUS";
const NAME: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SESSION: &str = "/org/freedesktop/portal/desktop/session/x/murmur";
const WAIT: Duration = Duration::from_secs(10);

type Options = HashMap<String, OwnedVariant>;

#[derive(Default)]
struct Log {
    app: String,
    triggers: Vec<(String, String)>,
}

struct Registry(Arc<Mutex<Log>>);

#[zbus::interface(name = "org.freedesktop.host.portal.Registry")]
impl Registry {
    fn register(&self, app: String, _options: Options) {
        self.0.lock().unwrap().app = app;
    }
}

struct Shortcuts(Arc<Mutex<Log>>);

fn text(options: &Options, name: &str) -> String {
    String::try_from(options[name].clone()).unwrap()
}

/// Answers as a portal does: with a signal from an object of its own.
async fn answer(
    connection: &Connection,
    sender: &str,
    options: &Options,
    results: HashMap<&str, Variant<'_>>,
) -> OwnedObjectPath {
    let sender = sender.trim_start_matches(':').replace('.', "_");
    let path = format!("{PATH}/request/{sender}/{}", text(options, "handle_token"));
    let request = "org.freedesktop.portal.Request";
    let nobody = None::<&str>;
    let body = (0u32, results);
    let sent = connection.emit_signal(nobody, path.as_str(), request, "Response", &body);
    sent.await.unwrap();
    path.try_into().unwrap()
}

#[zbus::interface(name = "org.freedesktop.portal.GlobalShortcuts")]
impl Shortcuts {
    async fn create_session(
        &self,
        options: Options,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> OwnedObjectPath {
        let results = HashMap::from([("session_handle", Variant::from(SESSION))]);
        answer(connection, header.sender().unwrap(), &options, results).await
    }

    async fn bind_shortcuts(
        &self,
        session: OwnedObjectPath,
        shortcuts: Vec<(String, Options)>,
        _parent: String,
        options: Options,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> OwnedObjectPath {
        assert_eq!(session.as_str(), SESSION);
        let wanted = shortcuts.iter();
        let wanted = wanted.map(|(id, about)| (id.clone(), text(about, "preferred_trigger")));
        self.0.lock().unwrap().triggers = wanted.collect();
        // The Human allowed all but the last, with other keys for the first.
        let bound: Vec<(String, HashMap<&str, Variant<'_>>)> = shortcuts[..3]
            .iter()
            .map(|(id, _)| {
                let about = HashMap::from([("trigger_description", Variant::from("Meta+F1"))]);
                (id.clone(), about)
            })
            .collect();
        let results = HashMap::from([("shortcuts", Variant::from(bound))]);
        answer(connection, header.sender().unwrap(), &options, results).await
    }
}

#[test]
fn the_desktop_is_asked_and_its_presses_arrive() {
    if std::env::var_os(PRIVATE).is_none() {
        let status = Command::new("dbus-run-session")
            .arg("--")
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", "the_desktop_is_asked_and_its_presses_arrive"])
            .arg("--nocapture")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env(PRIVATE, "1")
            .status();
        match status {
            Ok(status) => assert!(status.success()),
            Err(_) => eprintln!("dbus-run-session is missing, so this was not tested"),
        }
        return;
    }
    let log = Arc::new(Mutex::new(Log::default()));
    let desktop = block_on(async {
        connection::Builder::session()
            .serve_at(PATH, Shortcuts(log.clone()))
            .serve_at(PATH, Registry(log.clone()))
            .name(NAME)
            .build()
            .await
    });
    let desktop = desktop.unwrap();
    let (ready, is_ready) = mpsc::channel();
    let (press, pressed) = mpsc::channel();
    std::thread::spawn(move || {
        let ready = move |bound| ready.send(bound).unwrap();
        portal::listen(&Hotkeys::default(), ready, move |action| {
            press.send(action).unwrap();
        })
    });
    let bound = is_ready.recv_timeout(WAIT).unwrap();
    assert_eq!(bound.len(), 3);
    assert_eq!(bound[0], (Action::SendClipboard, "Meta+F1".into()));
    {
        let log = log.lock().unwrap();
        assert_eq!(log.app, portal::APP);
        assert_eq!(
            log.triggers[1],
            ("murmur-add".into(), "CTRL+ALT+SHIFT+equal".into())
        );
    }
    let activate = |session: &str, id: &str| {
        let session = OwnedObjectPath::try_from(session.to_owned()).unwrap();
        let body = (session, id, 1u64, HashMap::<&str, Variant<'_>>::new());
        let interface = "org.freedesktop.portal.GlobalShortcuts";
        let nobody = None::<&str>;
        block_on(desktop.emit_signal(nobody, PATH, interface, "Activated", &body)).unwrap();
    };
    // Those of another program are not murmur's.
    activate(
        "/org/freedesktop/portal/desktop/session/y/other",
        "murmur-copy",
    );
    activate(SESSION, "murmur-paste");
    assert_eq!(pressed.recv_timeout(WAIT).unwrap(), Action::History);
}
