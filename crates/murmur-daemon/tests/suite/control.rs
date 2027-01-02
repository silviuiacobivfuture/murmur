//! One machine of the Human sets another one, with two whole daemons for each kind of
//! control.

use std::sync::{Arc, Mutex};

use murmur_client::Client;
use murmur_core::Popups;
use murmur_proto::*;

use super::{changes::PIN, ssh::with_pin};
use crate::common::*;

pub fn beta() -> murmur_core::Label {
    "beta".parse().unwrap()
}

pub fn secret(text: &str) -> Secret {
    Secret(text.into())
}

pub fn allow(before: Option<&str>, password: Option<&str>) -> Request {
    Request::Control(ControlAsk::Allow {
        machine: beta(),
        allowed: true,
        before: before.map(secret),
        password: password.map(secret),
    })
}

pub fn on_beta(change: Request) -> Request {
    wanted(change, None, false, None)
}

pub fn wanted(change: Request, room: Option<&str>, sure: bool, password: Option<&str>) -> Request {
    Request::Control(ControlAsk::Do {
        machine: beta(),
        room: room.map(String::from),
        change: Box::new(change),
        sure,
        password: password.map(secret),
    })
}

/// Both sides end their connections when it changes how files are sent, so beta can be away
/// for a moment.
async fn until_there(client: &mut Client, request: &Request) -> Reply {
    for _ in 0..100 {
        match client.request(request).await {
            Ok(reply) => return reply,
            Err(error) => assert_eq!(error.failure().code, "control.away"),
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("beta stayed away")
}

pub async fn control(client: &mut Client, request: Request) -> ControlReply {
    match client.request(&request).await.unwrap() {
        Reply::Control(reply) => reply,
        other => panic!("unexpected {other:?}"),
    }
}

pub async fn done(client: &mut Client, request: Request) -> Reply {
    match control(client, request).await {
        ControlReply::Done { answer } => *answer,
        other => panic!("unexpected {other:?}"),
    }
}

pub async fn code(client: &mut Client, request: Request) -> String {
    client.request(&request).await.unwrap_err().failure().code
}

pub async fn look(client: &mut Client) -> MachineSettings {
    let look = ControlAsk::Look {
        machine: beta(),
        room: None,
    };
    match control(client, Request::Control(look)).await {
        ControlReply::Settings(settings) => *settings,
        other => panic!("unexpected {other:?}"),
    }
}

/// Both in a room with a PIN, and beta takes changes from alpha. Alpha's client gave
/// the PIN.
pub async fn open() -> (Machine, Machine, Client) {
    let (a, b) = with_pin().await;
    let mut human = a.unlocked(PIN).await;
    human.request(&allow(None, Some(PASSWORD))).await.unwrap();
    (a, b, human)
}

/// Stands in for the program, and notes what it was asked.
pub fn program() -> (murmur_daemon::Program, Arc<Mutex<Vec<LocalAsk>>>) {
    let asked = Arc::<Mutex<Vec<LocalAsk>>>::default();
    let notes = asked.clone();
    let program = move |ask: LocalAsk| {
        let mut reply = LocalReply::default();
        match &ask {
            LocalAsk::Look => {
                reply.place = Some(LocalPlace {
                    cursor: "files".into(),
                    terminal: None,
                    keys: None,
                    at_login: None,
                    screen: None,
                });
            }
            LocalAsk::TestKeys { seconds } => reply.text = format!("{seconds} seconds"),
            _ => reply.text = "ok".into(),
        }
        notes.lock().unwrap().push(ask);
        let answer: std::pin::Pin<Box<dyn Future<Output = _> + Send>> =
            Box::pin(async move { Ok(reply) });
        answer
    };
    (Arc::new(program), asked)
}

fn storage_limits() -> [Request; 2] {
    let limits = Limits {
        messages: Some(300),
        clips: Some(20),
        bytes: None,
    };
    let files = FileLimits {
        space: 5_000,
        automatic: 7,
    };
    [
        Request::SetLimits { limits },
        Request::SetFileLimits { limits: files },
    ]
}

fn simple() -> Vec<Request> {
    let mut all = storage_limits().to_vec();
    all.extend([
        Request::SetFastSending { enabled: true },
        Request::SetPopups {
            popups: Popups::Off,
        },
        Request::Updates(UpdateAsk::Look { enabled: false }),
        Request::Route(RouteAsk::Set { always_ask: true }),
    ]);
    all
}

fn is_set(now: &MachineSettings) -> bool {
    now.popups == Popups::Off
        && now.fast_sending
        && !now.update_check
        && now.always_ask
        && now.storage.limits.messages == Some(300)
        && now.storage.files.space == 5_000
}

#[tokio::test(flavor = "multi_thread")]
async fn what_beta_keeps_for_itself_is_set_from_alpha_after_a_yes() {
    let (a, b) = with_pin().await;
    let mut human = a.unlocked(PIN).await;
    // To look needs no yes there.
    let before = look(&mut human).await;
    assert_eq!(before.control, Allowed::No);
    assert!(!is_set(&before));
    for change in simple() {
        let refused = code(&mut human, on_beta(change)).await;
        assert_eq!(refused, "control.not_allowed");
    }
    assert_eq!(code(&mut human, allow(None, None)).await, "proof.password");
    human.request(&allow(None, Some(PASSWORD))).await.unwrap();
    for change in simple() {
        match until_there(&mut human, &on_beta(change)).await {
            Reply::Control(ControlReply::Done { answer }) => assert_eq!(*answer, Reply::Done),
            // The connections began again after the change of how files are sent.
            Reply::Control(ControlReply::Waits { .. }) => {}
            other => panic!("unexpected {other:?}"),
        }
        let is_there = |status: &Status| all_online(2)(status) && status.waiting.is_empty();
        a.until("beta has it", is_there).await;
    }
    // Both sides begin their connections again after a change of how files are sent,
    // and the last end may only come now. So one answer is not enough.
    let ask = Request::Control(ControlAsk::Look {
        machine: beta(),
        room: None,
    });
    let mut in_a_row = 0;
    for _ in 0..200 {
        match human.request(&ask).await {
            Ok(_) => in_a_row += 1,
            Err(error) => {
                assert_eq!(error.failure().code, "control.away");
                in_a_row = 0;
            }
        }
        if in_a_row == 15 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(in_a_row, 15, "beta does not stay connected");
    let now = look(&mut human).await;
    assert_eq!(now.control, Allowed::Yes);
    assert!(is_set(&now), "{now:?}");
    let there = b.status().await;
    assert_eq!(there.popups, Popups::Off);
    // Nothing changed here.
    assert_eq!(a.status().await.popups, Popups::default());
    // What each command reads comes in its own form too.
    let storage = until_there(&mut human, &on_beta(Request::Storage)).await;
    let Reply::Control(ControlReply::Done { answer }) = storage else {
        panic!("not done: {storage:?}");
    };
    let Reply::Storage(storage) = *answer else {
        panic!("no storage: {answer:?}");
    };
    assert_eq!(storage.limits.clips, Some(20));

    // The yes ends without any PIN.
    let mut anybody = a.client().await;
    let forbid = ControlAsk::Allow {
        machine: beta(),
        allowed: false,
        before: None,
        password: None,
    };
    anybody.request(&Request::Control(forbid)).await.unwrap();
    let again = simple().remove(0);
    let refused = code(&mut human, on_beta(again)).await;
    assert_eq!(refused, "control.not_allowed");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_what_is_listed_passes_and_a_room_without_a_pin_sets_nothing() {
    let (a, _b, mut human) = open().await;
    for change in [
        Request::Status,
        Request::RemoveMachine { machine: beta() },
        Request::SetPin {
            current: None,
            new: None,
            password: None,
        },
        Request::CopyText { text: "t".into() },
        Request::ChangeNets {
            change: NetChange::Remove {
                net: "home".parse().unwrap(),
            },
            password: secret(PASSWORD),
        },
        on_beta(Request::Storage),
    ] {
        let refused = code(&mut human, on_beta(change)).await;
        assert_eq!(refused, "control.not_offered");
    }
    // A program here has no PIN.
    let refused = a.code(on_beta(simple().remove(0))).await;
    assert_eq!(refused, "control.locked");

    let (a, _b) = pair().await;
    let refused = a.code(on_beta(simple().remove(0))).await;
    assert_eq!(refused, "control.no_pin");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_program_there_does_its_part() {
    let (a, mut b, mut human) = open().await;
    let install = LocalAsk::InstallKeys {
        copy: Some("Super+Alt+C".into()),
        add: None,
        paste: None,
        window: None,
    };
    let refused = code(&mut human, on_beta(Request::Local(install.clone()))).await;
    assert_eq!(refused, "control.no_program");
    let (stand_in, asked) = program();
    b.stop().await;
    b.program = Some(stand_in);
    b.resume().await;
    a.until("beta is back", all_online(2)).await;
    let test = LocalAsk::TestKeys { seconds: 900 };
    for ask in [
        install.clone(),
        test,
        LocalAsk::RemoveKeys,
        LocalAsk::Cursor {
            shows: "all".into(),
        },
        LocalAsk::Terminal {
            program: Some("kitty".into()),
        },
        LocalAsk::Check,
    ] {
        let reply = done(&mut human, on_beta(Request::Local(ask.clone()))).await;
        let Reply::Local(reply) = reply else {
            panic!("unexpected {reply:?}");
        };
        if let LocalAsk::TestKeys { .. } = ask {
            // Not for as long as somebody likes.
            assert_eq!(reply.text, "40 seconds");
        }
    }
    let warned = control(&mut human, on_beta(Request::Local(LocalAsk::Restart))).await;
    assert!(matches!(warned, ControlReply::Warns { lines } if !lines.is_empty()));
    assert!(!asked.lock().unwrap().contains(&LocalAsk::Restart));
    let page = on_beta(Request::SetWeb { enabled: false });
    let warned = control(&mut human, page).await;
    assert!(matches!(warned, ControlReply::Warns { lines } if lines.len() == 1));
    let sure = wanted(Request::Local(LocalAsk::Restart), None, true, None);
    done(&mut human, sure).await;
    let asked = asked.lock().unwrap().clone();
    assert!(asked.contains(&install) && asked.contains(&LocalAsk::Restart));
    let place = look(&mut human).await.local.unwrap();
    assert_eq!(place.cursor, "files");
}

#[tokio::test(flavor = "multi_thread")]
async fn harmless_changes_wait_for_a_machine_that_is_away() {
    let (mut a, mut b, mut human) = open().await;
    b.stop().await;
    a.until("beta is away", |status| !all_online(2)(status))
        .await;
    for change in [
        Request::Leave,
        Request::Defaults(DefaultsAsk::Password {
            new: Some(secret("a default password")),
            current: None,
        }),
        Request::Local(LocalAsk::RemoveKeys),
        Request::Storage,
    ] {
        assert_eq!(code(&mut human, on_beta(change)).await, "control.away");
    }
    let popups = |popups| on_beta(Request::SetPopups { popups });
    for wanted in [Popups::Buttons, Popups::Off] {
        let reply = control(&mut human, popups(wanted)).await;
        assert!(matches!(reply, ControlReply::Waits { .. }));
    }
    let sending = on_beta(Request::SetFastSending { enabled: true });
    let ControlReply::Waits { id } = control(&mut human, sending).await else {
        panic!("it does not wait");
    };
    // The newer one took the place of the older one.
    let waiting = a.status().await.waiting;
    assert_eq!(waiting.len(), 2);
    assert!(waiting.iter().all(|one| !one.needs_pin), "{waiting:?}");
    let back = Request::Control(ControlAsk::TakeBack { id: id.clone() });
    human.request(&back).await.unwrap();
    assert_eq!(code(&mut human, back).await, "control.unknown");
    b.resume().await;
    a.until("it arrived", |status| status.waiting.is_empty())
        .await;
    assert_eq!(b.status().await.popups, Popups::Off);
    assert!(!b.status().await.fast_sending);

    // The PIN is not on the disk, so after a restart it is asked for again.
    b.stop().await;
    a.until("beta is away", |status| !all_online(2)(status))
        .await;
    control(&mut human, popups(Popups::Simple)).await;
    let file = std::fs::read_to_string(a.folder.path().join("data/later.json")).unwrap();
    assert!(!file.contains(PIN), "{file}");
    a.stop().await;
    a.resume().await;
    b.resume().await;
    a.until("beta is back", all_online(2)).await;
    let waiting = a.status().await.waiting;
    assert!(waiting[0].needs_pin, "{waiting:?}");
    assert_eq!(b.status().await.popups, Popups::Off);
    let mut human = a.unlocked(PIN).await;
    done(&mut human, popups(Popups::Simple)).await;
    assert_eq!(b.status().await.popups, Popups::Simple);
    a.until("nothing waits", |status| status.waiting.is_empty())
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn this_machine_is_set_in_the_same_way() {
    let (_a, b) = with_pin().await;
    let mut human = b.unlocked(PIN).await;
    // No yes is needed on the machine itself, only its PIN.
    for change in simple() {
        done(&mut human, on_beta(change)).await;
    }
    assert!(is_set(&look(&mut human).await));
    let warned = control(&mut human, on_beta(Request::Leave)).await;
    assert!(matches!(warned, ControlReply::Warns { .. }));
    assert!(b.status().await.room.is_some());
}
