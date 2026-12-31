//! What machines tell each other about themselves, and to whom not.

use std::{fs, time::Duration};

use murmur_client::Client;
use murmur_proto::{
    Disk, DiskAsk, DiskScan, Known, Live, MachineAsk, MachineReply, MachineTopic, Missing,
    PeerWork, Reply, Request, WarningLimits, WorkAnswer, WorkRefusal,
};

use super::{
    humans::office,
    work::{set_pin, unlocked},
    work_access::{ask_raw, instead_of},
};
use crate::common::{Machine, pair, raw::hello};

fn about(machine: Option<&str>, about: MachineTopic) -> Request {
    Request::Machine(MachineAsk {
        machine: machine.map(|name| name.parse().unwrap()),
        about,
    })
}

async fn ask(client: &mut Client, machine: Option<&str>, topic: MachineTopic) -> MachineReply {
    match client.request(&about(machine, topic)).await.unwrap() {
        Reply::Machine(reply) => reply,
        other => panic!("unexpected {other:?}"),
    }
}

async fn code(client: &mut Client, machine: Option<&str>, topic: MachineTopic) -> String {
    let answer = client.request(&about(machine, topic)).await;
    answer.unwrap_err().failure().code
}

async fn live(client: &mut Client, machine: Option<&str>, after: u64) -> Live {
    let wait_ms = 10_000;
    match ask(client, machine, MachineTopic::Live { after, wait_ms }).await {
        MachineReply::Live(live) => live,
        other => panic!("unexpected {other:?}"),
    }
}

async fn disk(client: &mut Client, machine: Option<&str>, topic: DiskAsk) -> DiskScan {
    match ask(client, machine, MachineTopic::Disk(topic)).await {
        MachineReply::Disk(scan) => scan,
        other => panic!("unexpected {other:?}"),
    }
}

fn scan(machine: &Machine) -> DiskAsk {
    let place = machine.folder.path().join("made up");
    let place = Some(place.to_str().unwrap().to_owned());
    DiskAsk::Scan { place }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_tells_its_own_human_everywhere() {
    let (a, b) = pair().await;
    let folder = b.folder.path().join("made up/large");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("file"), vec![1_u8; 300_000]).unwrap();
    let mut client = a.client().await;

    for name in [None, Some("alpha"), Some("beta")] {
        let MachineReply::Specs(specs) = ask(&mut client, name, MachineTopic::Specs).await else {
            panic!("no specs");
        };
        assert!(specs.memory > 0 && specs.threads > 0);
        assert!(!specs.disks.iter().any(|disk: &Disk| disk.total == 0));
    }
    let first = live(&mut client, Some("beta"), 0).await;
    let second = live(&mut client, Some("beta"), first.number).await;
    assert_eq!(second.number, first.number + 1);
    assert!(second.at > first.at && second.memory.used > 0);
    // Without a PIN no names go to another machine.
    assert_eq!(second.processes, Known::Missing(Missing::NeedsPin));
    let here = live(&mut client, None, 0).await;
    assert!(here.processes.value().is_some_and(|all| !all.is_empty()));
    let refused = MachineTopic::Disk(scan(&b));
    let refused = code(&mut client, Some("beta"), refused).await;
    assert_eq!(refused, "machine.pin_needed");
    let nobody = code(&mut client, Some("nobody"), MachineTopic::Specs).await;
    assert_eq!(nobody, "machine.unknown");

    set_pin(&a).await;
    b.until("the PIN", |status| status.pin_set).await;
    assert_eq!(
        code(&mut client, None, MachineTopic::Specs).await,
        "control.locked"
    );
    let mut client = unlocked(&a).await;
    let seen = live(&mut client, Some("beta"), 0).await;
    assert!(seen.processes.value().is_some_and(|all| !all.is_empty()));

    let mut found = disk(&mut client, Some("beta"), scan(&b)).await;
    while found.running.is_some() {
        let show = DiskAsk::Show {
            place: None,
            under: Vec::new(),
            levels: 2,
            wait_ms: 5_000,
        };
        found = disk(&mut client, Some("beta"), show).await;
    }
    let found = found.found.unwrap();
    assert_eq!(found.part.files, 1);
    assert_eq!(found.part.parts[0].name, "large");
    let none = DiskAsk::Scan {
        place: Some("/no such folder".into()),
    };
    let none = code(&mut client, Some("beta"), MachineTopic::Disk(none)).await;
    assert_eq!(none, "disk.no_folder");
}

#[tokio::test(flavor = "multi_thread")]
async fn limits_of_another_machine_are_kept_there() {
    let (a, mut b) = pair().await;
    let mut client = a.client().await;
    let limits = WarningLimits {
        memory: 0,
        ..WarningLimits::default()
    };
    let set = MachineTopic::SetWarnings(limits.clone());
    ask(&mut client, Some("beta"), set).await;
    b.stop().await;
    let away = code(&mut client, Some("beta"), MachineTopic::Specs).await;
    assert_eq!(away, "machine.away");
    b.resume().await;
    let mut client = b.client().await;
    let kept = ask(&mut client, None, MachineTopic::Warnings).await;
    let MachineReply::Warnings { limits: kept, .. } = kept else {
        panic!("unexpected {kept:?}");
    };
    assert_eq!(kept, limits);
}

/// Other Humans get the same answer to everything, with a PIN and without.
#[tokio::test(flavor = "multi_thread")]
async fn guests_learn_nothing_about_a_machine() {
    let (a, _b, mut c) = office().await;
    let mut client = c.client().await;
    let refused = code(&mut client, Some("alpha"), MachineTopic::Specs).await;
    assert_eq!(refused, "machine.not_yours");
    let (_raw, peer) = instead_of(&mut c, &a).await;
    let _streams = hello(&peer).await;
    for has_pin in [false, true] {
        if has_pin {
            set_pin(&a).await;
        }
        for topic in [
            MachineTopic::Specs,
            MachineTopic::Warnings,
            MachineTopic::Disk(scan(&a)),
        ] {
            let ask = serde_json::to_string(&PeerWork::Machine(topic)).unwrap();
            let answer = tokio::time::timeout(Duration::from_secs(5), ask_raw(&peer, &ask));
            let unknown = WorkAnswer::Refused(WorkRefusal::Unknown);
            assert_eq!(answer.await.unwrap(), Some(unknown), "{ask}");
        }
    }
}
