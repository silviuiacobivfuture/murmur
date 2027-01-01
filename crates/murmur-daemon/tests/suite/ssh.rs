//! Reaching another machine by SSH, with whole daemons and a real SSH server that
//! belongs to the test.

use std::{
    fs,
    io::{self, Write},
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_cli::{Ask, Env, run_with};
use murmur_client::Client;
use murmur_proto::{Reply, Request, Secret, SshAccess, SshAsk, SshInfo};

use super::{changes::PIN, humans::office};
use crate::common::{
    Machine, PASSWORD, PATIENCE, pair,
    sshd::{Sshd, keys_file, make_key},
};

pub const FOREIGN: &str = "# mine\nssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA me@desk\r\nno end";

fn beta() -> murmur_core::Label {
    "beta".parse().unwrap()
}

/// With what the Human types for their first yes from another machine.
pub fn allow(port: Option<u16>) -> Request {
    allow_with(port, None, Some(PASSWORD))
}

pub fn allow_with(port: Option<u16>, before: Option<&str>, password: Option<&str>) -> Request {
    Request::Ssh(SshAsk::Allow {
        machine: beta(),
        allowed: true,
        port,
        before: before.map(|pin| Secret(pin.into())),
        password: password.map(|text| Secret(text.into())),
    })
}

fn connect(key: &str) -> Request {
    Request::Ssh(SshAsk::Connect {
        machine: beta(),
        key: key.into(),
    })
}

pub async fn code(client: &mut Client, request: Request) -> String {
    client.request(&request).await.unwrap_err().failure().code
}

async fn look(machine: &Machine) -> SshInfo {
    let look = Request::Ssh(SshAsk::Look { machine: beta() });
    match machine.ask(look).await.unwrap() {
        Reply::Ssh(info) => info,
        other => panic!("unexpected {other:?}"),
    }
}

async fn enter(client: &mut Client, key: &str) -> SshAccess {
    match client.request(&connect(key)).await.unwrap() {
        Reply::SshAccess(access) => access,
        other => panic!("unexpected {other:?}"),
    }
}

/// Both machines in a room with a PIN.
pub async fn with_pin() -> (Machine, Machine) {
    let (a, b) = pair().await;
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    (a, b)
}

fn put_foreign(machine: &Machine) {
    let file = keys_file(machine);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, FOREIGN).unwrap();
}

fn keys(machine: &Machine) -> String {
    fs::read_to_string(keys_file(machine)).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_is_good_for_one_connection_and_leaves_nothing() {
    let (a, b) = with_pin().await;
    let server = Sshd::start(&b);
    put_foreign(&b);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("one");
    let key = make_key(&file);
    let mut human = a.unlocked(PIN).await;

    // Nothing before the yes for this machine, which needs the PIN.
    assert_eq!(code(&mut human, connect(&key)).await, "ssh.not_allowed");
    assert_eq!(a.code(allow(Some(server.port))).await, "control.locked");
    human.request(&allow(Some(server.port))).await.unwrap();
    let mut info = look(&a).await;
    // On a busy computer the server can need longer than murmur waits for its greeting.
    for _ in 0..10 {
        if info.problem.is_none() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        info = look(&a).await;
    }
    assert!(
        info.allowed && !info.is_paused && info.problem.is_none(),
        "{info:?}"
    );
    assert_eq!(info.host_keys.len(), 1);
    let host = fs::read_to_string(server.folder.path().join("host.pub")).unwrap();
    assert!(host.starts_with(&info.host_keys[0]));

    assert_eq!(a.code(connect(&key)).await, "control.locked");
    for bad in ["", "ssh-ed25519 AAAA", &format!("{key}\n{key}")] {
        assert_eq!(code(&mut human, connect(bad)).await, "ssh.bad_key");
    }
    assert_eq!(keys(&b), FOREIGN);
    assert!(!server.login(&file, &[], "true").status.success());

    let access = enter(&mut human, &key).await;
    let shown = keys(&b);
    let line = shown.strip_suffix(FOREIGN).unwrap();
    assert!(
        line.starts_with("restrict,pty,from=\"127.0.0.1\",expiry-time=\""),
        "{line}"
    );
    let done = server.login(&file, &[], "echo in");
    assert_eq!(done.stdout, b"in\n", "{done:?}");
    // No way on from there, nor back.
    let far = server.login(
        &file,
        &["-o", "ExitOnForwardFailure=yes", "-R", "0:127.0.0.1:1"],
        "true",
    );
    assert!(!far.status.success(), "{far:?}");
    let other = folder.path().join("other");
    make_key(&other);
    assert!(!server.login(&other, &[], "true").status.success());

    let close = Request::Ssh(SshAsk::Close {
        machine: beta(),
        id: access.id,
    });
    a.ask(close).await.unwrap();
    assert_eq!(keys(&b), FOREIGN);
    assert!(!server.login(&file, &[], "true").status.success());
}

/// Without murmur's help, by the clock of the server and by its view of the address.
#[tokio::test(flavor = "multi_thread")]
async fn the_server_itself_refuses_old_and_moved_keys() {
    let (a, b) = with_pin().await;
    let server = Sshd::start(&b);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("one");
    let key = make_key(&file);
    let mut human = a.unlocked(PIN).await;
    human.request(&allow(Some(server.port))).await.unwrap();
    enter(&mut human, &key).await;
    let good = keys(&b);
    let (start, rest) = good.split_once("expiry-time=\"").unwrap();
    let old = format!("{start}expiry-time=\"20200101000000Z{}", &rest[15..]);
    // Each differs from the good one in one thing.
    let moved = good.replace("127.0.0.1", "100.64.0.9");
    for (bad, refused) in [(old, 1), (moved, 2)] {
        fs::write(keys_file(&b), bad).unwrap();
        assert!(!server.login(&file, &[], "true").status.success());
        let log = server.log();
        assert_eq!(
            log.matches("Refused by key options").count(),
            refused,
            "{log}"
        );
    }
    fs::write(keys_file(&b), good).unwrap();
    assert!(server.login(&file, &[], "true").status.success());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_and_the_end_of_the_yes_leave_no_line() {
    let (a, mut b) = with_pin().await;
    let server = Sshd::start(&b);
    put_foreign(&b);
    let key = make_key(&server.folder.path().join("one"));
    let mut human = a.unlocked(PIN).await;
    human.request(&allow(Some(server.port))).await.unwrap();

    enter(&mut human, &key).await;
    let left = keys(&b);
    assert_ne!(left, FOREIGN);
    // Anybody may take the yes back, and that ends open keys too.
    let forbid = Request::Ssh(SshAsk::Allow {
        machine: beta(),
        allowed: false,
        port: None,
        before: None,
        password: None,
    });
    a.ask(forbid).await.unwrap();
    assert_eq!(keys(&b), FOREIGN);
    assert_eq!(code(&mut human, connect(&key)).await, "ssh.not_allowed");

    human.request(&allow(None)).await.unwrap();
    enter(&mut human, &key).await;
    b.stop().await;
    assert_eq!(keys(&b), FOREIGN);
    // As after a crash, with a copy that was never finished.
    fs::write(keys_file(&b), &left).unwrap();
    let copy = keys_file(&b).with_file_name(".authorized_keys.murmur-0011");
    fs::write(&copy, "x").unwrap();
    b.resume().await;
    assert_eq!(keys(&b), FOREIGN);
    assert!(!copy.exists());
}

/// Whoever took a machine of the room does not know the PIN, or sets a new one.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_pin_pauses_it_until_the_human_shows_the_old_one() {
    let (a, b) = with_pin().await;
    let key = make_key(&a.folder.path().join("one"));
    let mut human = a.unlocked(PIN).await;
    human.request(&allow(Some(1))).await.unwrap();
    a.set_pin(Some(PIN), Some("8642")).await;
    let mut human = a.unlocked("8642").await;
    let paused = async {
        while !look(&a).await.is_paused {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, paused).await.unwrap();
    assert_eq!(code(&mut human, connect(&key)).await, "proof.paused");
    assert_eq!(
        code(&mut human, allow_with(None, None, None)).await,
        "proof.paused"
    );
    assert_eq!(
        code(&mut human, allow_with(None, Some("0000"), None)).await,
        "proof.wrong_pin"
    );
    human
        .request(&allow_with(None, Some(PIN), None))
        .await
        .unwrap();
    assert!(!look(&a).await.is_paused);
    // At that machine itself, the PIN of now is enough.
    a.set_pin(Some("8642"), Some(PIN)).await;
    let there = async {
        loop {
            let mut client = b.client().await;
            let pin = Secret(PIN.into());
            if client.request(&Request::Unlock { pin }).await.is_ok() {
                return client;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    let mut there = tokio::time::timeout(PATIENCE, there).await.unwrap();
    there.request(&allow(None)).await.unwrap();
    assert!(!look(&a).await.is_paused);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_pin_and_for_other_humans_there_is_no_way() {
    let (a, b, c) = office().await;
    let key = make_key(&a.folder.path().join("one"));
    let mut client = a.client().await;
    assert_eq!(code(&mut client, connect(&key)).await, "ssh.no_pin");
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    let mut human = a.unlocked(PIN).await;
    let gamma = Request::Ssh(SshAsk::Look {
        machine: "gamma".parse().unwrap(),
    });
    assert_eq!(code(&mut human, gamma).await, "human.not_yours");
    let look = Request::Ssh(SshAsk::Look { machine: beta() });
    assert_eq!(c.code(look).await, "human.not_yours");
    // The machine where the Human sits is no other machine.
    let here = Request::Ssh(SshAsk::Connect {
        machine: "alpha".parse().unwrap(),
        key,
    });
    assert_eq!(code(&mut human, here).await, "ssh.here");
}

#[derive(Clone, Default)]
struct Shown(Arc<Mutex<Vec<u8>>>);

impl Write for Shown {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Shown {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

struct Typist;

impl Ask for Typist {
    fn line(&mut self, _: &str) -> io::Result<Option<String>> {
        Ok(Some("y".into()))
    }

    fn secret(&mut self, prompt: &str) -> io::Result<Option<String>> {
        let is_password = prompt.contains("assword");
        let typed = if is_password { PASSWORD } else { PIN };
        Ok(Some(typed.into()))
    }
}

/// `murmur` as the Human runs it on a machine: the exit code, and all that it said.
async fn murmur(machine: &Machine, inside_claude: bool, line: &[&str]) -> (u8, String) {
    let shown = Shown::default();
    let mut env = Env::real();
    env.socket = machine.socket();
    env.out = Box::new(shown.clone());
    env.err = Box::new(shown.clone());
    env.ask = Some(Box::new(Typist));
    env.pin_terminal = Some(Box::new(Typist));
    env.can_draw = false;
    env.inside_claude = inside_claude;
    env.width = None;
    let line = ["murmur"].iter().chain(line).map(Into::into);
    let line: Vec<std::ffi::OsString> = line.collect();
    let code = run_with(line, Vec::new(), &mut env).await;
    (code, shown.text())
}

/// The way of the Human from the first yes to a command there, with the `ssh` of this
/// computer. Its own settings and keys do not take part.
#[tokio::test(flavor = "multi_thread")]
async fn the_command_line_asks_once_and_then_connects() {
    let (a, b) = with_pin().await;
    let server = Sshd::start(&b);
    put_foreign(&b);
    let port = server.port.to_string();
    let (code, said) = murmur(&a, false, &["ssh", "beta", "--allow", "--port", &port]).await;
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("Whoever knows the PIN") && said.contains("--forbid"),
        "{said}"
    );

    let mark = b.folder.path().join("it's a mark");
    let command = format!("echo \"$SSH_CONNECTION\" > \"{}\"; exit 7", mark.display());
    let (code, said) = murmur(&a, false, &["ssh", "beta", "--fresh", "--", &command]).await;
    assert_eq!(code, 7, "{said}\n{}", server.log());
    assert!(fs::read_to_string(&mark).unwrap().starts_with("127.0.0.1 "));
    assert_eq!(keys(&b), FOREIGN);

    // Another server at that address is noticed before anything is said to it.
    let (code, said) = murmur(&a, false, &["ssh", "beta", "--check"]).await;
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("murmur may     yes"), "{said}");
    for line in [&["ssh", "beta"][..], &["ssh", "beta", "--allow"]] {
        let (_, said) = murmur(&a, true, line).await;
        assert!(said.contains("cli.by_hand"), "{said}");
    }
    let (_, said) = murmur(&a, false, &["ssh", "beta", "--forbid"]).await;
    assert!(said.contains("opens beta no more"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_opens_where_the_human_sits() {
    let (a, b) = with_pin().await;
    let window = |on: Option<&str>| {
        Request::Ssh(SshAsk::Window {
            machine: beta(),
            on: on.map(|on| on.parse().unwrap()),
        })
    };
    assert_eq!(a.code(window(None)).await, "control.locked");
    let mut human = b.unlocked(PIN).await;
    assert_eq!(code(&mut human, window(None)).await, "ssh.here");
    let mut desktop = a.client().await;
    desktop.request(&Request::Subscribe).await.unwrap();
    human.request(&window(Some("alpha"))).await.unwrap();
    let expected = murmur_proto::Activity::OpenSsh { machine: beta() };
    let opened =
        async { while desktop.next().await.unwrap() != Reply::Activity(expected.clone()) {} };
    tokio::time::timeout(PATIENCE, opened).await.unwrap();
}
