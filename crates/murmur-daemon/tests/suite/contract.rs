//! What every package relies on: who may ask, and what machines of different
//! versions ask each other.

use std::time::Duration;

use murmur_client::Client;
use murmur_proto::{
    ArrangeAsk, At, ChangeAsk, DialogReply, EntryId, Event, FileAnswer, FileLimits, FileRequest,
    Greeting, PageAsk, PeerAsk, PeerWork, PhoneId, PlaneAsk, Reply, Request, RoomAsk, Secret,
    TaskAsk, UpdateAnswer, UpdateAsk, WORK_PROTOCOL, WorkAnswer, WorkAsk, WorkRefusal,
};
use tokio::time::timeout;

use crate::common::{
    Machine, PATIENCE, all_online, items, pair,
    raw::{Raw, hear, hello_as, say},
};

async fn code(client: &mut Client, request: Request) -> String {
    client.request(&request).await.unwrap_err().failure().code
}

fn work() -> WorkAsk {
    WorkAsk {
        agent: "one@alpha".parse().unwrap(),
        subagent: None,
        at: At::Newest,
        wait_ms: 0,
    }
}

fn rename(name: &str) -> Request {
    let name = name.parse().unwrap();
    Request::Arrange(ArrangeAsk::RenameRoom { name })
}

/// What is not built yet still answers something that can be shown.
#[tokio::test(flavor = "multi_thread")]
async fn new_requests_have_an_answer_from_the_start() {
    let (a, b) = pair().await;
    a.enable("sa", "one").await;
    a.enable("sb", "two").await;
    let why = Request::Room(RoomAsk::Why {
        from: "one@alpha".parse().unwrap(),
        to: "two@alpha".parse().unwrap(),
    });
    let Reply::Why(verdict) = a.ask(why).await.unwrap() else {
        panic!("no verdict");
    };
    assert_eq!(verdict.policy, murmur_core::Policy::Ask);
    assert_eq!(verdict.because, murmur_core::Line::Default);
    let list = Request::Task(TaskAsk::List {
        project: None,
        closed: false,
    });
    let Reply::Tasks(tasks) = a.ask(list).await.unwrap() else {
        panic!("no list");
    };
    assert_eq!(tasks.problem.unwrap().code, "task.off");
    let templates = a.ask(Request::Room(RoomAsk::Templates)).await.unwrap();
    assert!(
        matches!(templates, Reply::Templates { templates } if templates.len() == 3 && templates.iter().all(|one| one.built_in))
    );

    // Every machine of the room hears of its new name.
    a.ask(rename("garden")).await.unwrap();
    let is_garden =
        |s: &murmur_proto::Status| s.room.as_ref().is_some_and(|r| r.as_str() == "garden");
    b.until("the new name", is_garden).await;
    let status = a.status().await;
    assert!(is_garden(&status) && status.rooms[0].name.as_str() == "garden");
}

const PIN: &str = "4711";

/// Whoever has not shown the PIN may refuse, but not agree, ask or look.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_human_may_do_what_matters() {
    let addresses = Default::default();
    let a = Machine::start(&addresses).await;
    a.create("alpha").await;
    let set = Request::SetPin {
        current: None,
        new: Some(Secret(PIN.into())),
        password: crate::common::password(),
    };
    a.ask(set).await.unwrap();
    let id = EntryId {
        author: a.status().await.machines[0].id,
        sequence: 1,
    };
    let to: murmur_core::Label = "alpha".parse().unwrap();
    let answer = |allow| Request::AnswerDialog {
        dialog: id,
        reply: DialogReply::Allow(allow),
    };
    let protected = [
        Request::Page(PageAsk::Move {
            to: Some(to.clone()),
        }),
        Request::Page(PageAsk::Never {
            machine: to.clone(),
            never: true,
        }),
        Request::Page(PageAsk::EndAll { keep: None }),
        Request::StartLead {
            machine: to,
            folder: None,
        },
        Request::WaitForLead,
        Request::AllowStart { allowed: true },
        answer(true),
        Request::Work(work()),
        Request::Leave,
        Request::Change(ChangeAsk::Answer {
            id,
            allow: true,
            seen: String::new(),
            note: String::new(),
        }),
        Request::Plane(PlaneAsk::Disconnect { account: None }),
        rename("garden"),
        Request::Updates(UpdateAsk::Answer {
            version: "9.9.9".into(),
            answer: UpdateAnswer::Skip,
        }),
    ];
    let mut client = a.client().await;
    for request in protected {
        let said = code(&mut client, request.clone()).await;
        assert_eq!(said, "control.locked", "{request:?}");
    }
    let no = Request::Change(ChangeAsk::Answer {
        id,
        allow: false,
        seen: String::new(),
        note: String::new(),
    });
    for request in [answer(false), no] {
        let said = code(&mut client, request.clone()).await;
        assert_ne!(said, "control.locked", "{request:?}");
    }
    // Even with the PIN, only the page gets passes for phones.
    let pin = Secret(PIN.into());
    client.request(&Request::Unlock { pin }).await.unwrap();
    let phone = PhoneId([1; 16]);
    let passes = Request::PhonePasses {
        phone,
        held: Vec::new(),
    };
    assert_eq!(code(&mut client, passes).await, "control.locked");
}

/// A machine that updated earlier must still get files from one that did not.
#[tokio::test(flavor = "multi_thread")]
async fn files_move_between_old_and_new_protocols() {
    for newest in [WORK_PROTOCOL - 1, WORK_PROTOCOL] {
        let (a, mut b) = pair().await;
        let path = a.folder.path().join("note.txt");
        std::fs::write(&path, "hello").unwrap();
        let files = vec![path];
        a.ask(Request::CopyFiles { files }).await.unwrap();
        let history = Request::History {
            before: None,
            limit: 1,
            with: None,
        };
        let item = items(a.ask(history).await.unwrap()).remove(0);
        let Event::ClipFiles(files) = item.event else {
            panic!("unexpected {item:?}");
        };
        let request = FileRequest {
            hash: files[0].hash,
            offset: 0,
        };

        b.stop().await;
        a.until("beta offline", |s| !all_online(2)(s)).await;
        let raw = Raw::instead_of(&b);
        let address = a.addresses.lock().unwrap()[0];
        let peer = raw.connect(&a, address).await;
        let _streams = hello_as(&peer, Greeting { oldest: 1, newest }).await;
        let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
        if newest < WORK_PROTOCOL {
            say(&mut send, &request).await;
        } else {
            say(&mut send, &PeerAsk::File(request)).await;
        }
        let answer = timeout(PATIENCE, hear::<FileAnswer>(&mut receive)).await;
        assert!(matches!(answer.unwrap(), Ok(FileAnswer::Follows)));
        let mut content = [0; 5];
        let read = timeout(PATIENCE, receive.read_exact(&mut content)).await;
        read.unwrap().unwrap();
        assert_eq!(&content, b"hello");
    }
}

/// This machine is the Human's own, so it is told what is missing.
#[tokio::test(flavor = "multi_thread")]
async fn the_work_of_an_agent_is_not_given_to_just_anyone() {
    let (a, mut b) = pair().await;
    a.enable("sa", "one").await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    let raw = Raw::instead_of(&b);
    let address = a.addresses.lock().unwrap()[0];
    let peer = raw.connect(&a, address).await;
    let newest = WORK_PROTOCOL;
    let _streams = hello_as(&peer, Greeting { oldest: 1, newest }).await;
    let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
    let ask = serde_json::to_string(&PeerWork::Work(work())).unwrap();
    say(&mut send, &PeerAsk::Work(ask)).await;
    let answer = timeout(Duration::from_secs(20), hear(&mut receive)).await;
    let answer: WorkAnswer = answer.unwrap().unwrap();
    assert_eq!(answer, WorkAnswer::Refused(WorkRefusal::PinNeeded));
}

/// The other direction: this machine asks one that did not update yet.
#[tokio::test(flavor = "multi_thread")]
async fn each_machine_is_asked_for_files_in_its_own_protocol() {
    for newest in [WORK_PROTOCOL - 1, WORK_PROTOCOL] {
        let (a, mut b) = pair().await;
        let limits = FileLimits {
            automatic: 0,
            ..FileLimits::default()
        };
        a.ask(Request::SetFileLimits { limits }).await.unwrap();
        let path = b.folder.path().join("note.txt");
        std::fs::write(&path, "hello").unwrap();
        let files = vec![path];
        b.ask(Request::CopyFiles { files }).await.unwrap();
        let find = async {
            loop {
                let history = Request::History {
                    before: None,
                    limit: 1,
                    with: None,
                };
                let newest = items(a.ask(history).await.unwrap()).remove(0);
                if let Event::ClipFiles(files) = newest.event {
                    return files[0].hash;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let hash = timeout(PATIENCE, find).await.unwrap();

        b.stop().await;
        a.until("beta offline", |s| !all_online(2)(s)).await;
        let raw = Raw::instead_of(&b);
        let address = a.addresses.lock().unwrap()[0];
        let peer = raw.connect(&a, address).await;
        let _streams = hello_as(&peer, Greeting { oldest: 1, newest }).await;
        let folder = a.folder.path().to_owned();
        let save = Request::SaveFile {
            hash,
            folder,
            packed: false,
        };
        let answered = async {
            let (_send, mut receive) = peer.connection.accept_bi().await.unwrap();
            if newest < WORK_PROTOCOL {
                hear::<FileRequest>(&mut receive).await.unwrap()
            } else {
                match hear::<PeerAsk>(&mut receive).await.unwrap() {
                    PeerAsk::File(request) => request,
                    other => panic!("unexpected {other:?}"),
                }
            }
        };
        let asked = tokio::select! {
            asked = timeout(PATIENCE, answered) => asked.unwrap(),
            reply = a.ask(save) => panic!("answered without asking: {reply:?}"),
        };
        assert_eq!(asked.hash, hash);
    }
}
