//! The yes for starting agents on a machine, given from another one, and the
//! folders that it covers.

use std::fs;

use murmur_proto::*;

use crate::common::{claude::*, *};

fn beta() -> murmur_core::Label {
    "beta".parse().unwrap()
}

fn allow(pin: &str, folders: Option<StartFolders>) -> Request {
    Request::Start(StartAsk::Allow {
        machine: beta(),
        allowed: true,
        folders,
        pin: Secret(pin.into()),
        before: None,
        password: None,
    })
}

fn only(folder: &str) -> Option<StartFolders> {
    Some(StartFolders {
        list: vec![folder.into()],
        any: false,
    })
}

fn start_in(folder: &str, create: bool) -> Request {
    Request::Start(StartAsk::New {
        machine: beta(),
        agent: NewAgent {
            folder: Some(folder.into()),
            create,
            window: Some(false),
            ..NewAgent::default()
        },
    })
}

async fn look(machine: &Machine) -> StartPlace {
    let look = Request::Start(StartAsk::Look { machine: beta() });
    match human(machine, look).await.unwrap() {
        Reply::Start(StartReply::Place(place)) => *place,
        other => panic!("unexpected {other:?}"),
    }
}

async fn browse(machine: &Machine, folder: Option<&str>) -> Result<StartList, String> {
    let browse = Request::Start(StartAsk::Browse {
        machine: beta(),
        folder: folder.map(Into::into),
    });
    match human(machine, browse).await {
        Ok(Reply::Start(StartReply::Folders(list))) => Ok(list),
        Err(error) => Err(error.failure().code),
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_yes_from_another_machine_needs_the_pin_and_names_its_folders() {
    let (a, b, claude) = leaderless().await;
    human(&b, Request::AllowStart { allowed: false })
        .await
        .unwrap();
    let home = b.folder.path();
    fs::create_dir_all(home.join("code/shop")).unwrap();
    fs::create_dir_all(home.join("code/.secret")).unwrap();
    fs::create_dir_all(home.join("private")).unwrap();
    std::os::unix::fs::symlink(home.join("private"), home.join("code/door")).unwrap();
    std::os::unix::fs::symlink("/etc", home.join("code/etc")).unwrap();

    assert!(!look(&a).await.allowed);
    // It is looked at there, whatever the machine in between says.
    assert_eq!(a.code(allow("0000", only("~/code"))).await, "pin.wrong");
    assert!(!look(&a).await.allowed);
    a.ask(allow(PIN, only("~/code"))).await.unwrap();
    let place = look(&a).await;
    assert!(place.allowed);
    assert_eq!(place.folders.list.len(), 1);
    assert!(place.recent[0].allowed && place.recent[0].path.ends_with("/code"));
    assert_eq!(place.no_window.unwrap().code, "start.no_desktop");
    let terms = place.terms.join(" ");
    assert!(terms.contains("/code") && terms.contains("PIN"), "{terms}");

    for (folder, create, code) in [
        ("~/private", false, "start.folder"),
        // No link and no detour leads out of it.
        ("~/code/door", false, "start.folder"),
        ("~/code/../private", false, "start.folder"),
        ("~/private/new", true, "start.folder"),
        ("~/code/a/b", true, "start.create"),
        ("~/code/..", true, "start.folder"),
        ("code/shop", false, "start.folder"),
    ] {
        assert_eq!(
            human_code(&a, start_in(folder, create)).await,
            code,
            "{folder}"
        );
    }
    human(&a, start_in("~/code/new", true)).await.unwrap();
    claude.key().await;
    let folder = home.join("code/new").canonicalize().unwrap();
    assert_eq!(claude.read("folder").trim(), folder.to_string_lossy());

    let list = browse(&a, Some("~/code")).await.unwrap();
    let names: Vec<_> = list.folders.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["door", "new", "shop"]);
    assert!(!list.folders[0].allowed && list.folders[2].allowed);
    for outside in ["/etc", "~/..", "~/code/.secret", "~/code/etc"] {
        assert_eq!(
            browse(&a, Some(outside)).await.unwrap_err(),
            "start.browse",
            "{outside}"
        );
    }
    assert_eq!(browse(&a, None).await.unwrap().parent, None);
}

/// It lasts, and any folder is a choice of its own.
#[tokio::test(flavor = "multi_thread")]
async fn any_folder_is_allowed_only_in_so_many_words() {
    let (a, mut b, claude) = leaderless().await;
    let free = tempfile::tempdir().unwrap();
    let free = free.path().to_string_lossy();
    assert_eq!(human_code(&a, start_in(&free, false)).await, "start.folder");
    let any = Some(StartFolders {
        list: Vec::new(),
        any: true,
    });
    a.ask(allow(PIN, any)).await.unwrap();
    // A yes without a word about folders changes nothing about them.
    a.ask(allow(PIN, None)).await.unwrap();
    b.stop().await;
    b.resume().await;
    a.until("beta is back", all_online(2)).await;
    human(&a, start_in(&free, false)).await.unwrap();
    claude.key().await;
}

/// Another Human in the room can ask, and learns nothing else.
#[tokio::test(flavor = "multi_thread")]
async fn machines_of_other_humans_can_only_be_asked() {
    let (a, _b, c) = super::humans::office().await;
    let alpha: murmur_core::Label = "alpha".parse().unwrap();
    let ask = |ask| Request::Start(ask);
    for wanted in [
        StartAsk::Look {
            machine: alpha.clone(),
        },
        StartAsk::New {
            machine: alpha.clone(),
            agent: NewAgent::default(),
        },
        StartAsk::Allow {
            machine: alpha.clone(),
            allowed: true,
            folders: None,
            pin: Secret(PIN.into()),
            before: None,
            password: None,
        },
    ] {
        assert_eq!(c.code(ask(wanted)).await, "start.not_yours");
    }
    c.ask(ask(StartAsk::Wish {
        machine: alpha,
        from: Sender::User,
        name: None,
        why: "w".into(),
    }))
    .await
    .unwrap();
    let wished = |status: &Status| {
        let facts = status.machines[0].facts.clone();
        let starts = facts.and_then(|facts| facts.starts).unwrap_or_default();
        starts.now.iter().any(|one| {
            let by = one.wish.as_ref().map(|wish| wish.by.as_str());
            by.is_some_and(|by| by.starts_with("bo"))
        })
    };
    a.until("the wish", wished).await;
}
