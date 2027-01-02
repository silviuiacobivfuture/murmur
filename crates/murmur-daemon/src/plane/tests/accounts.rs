//! Several accounts of one Human, on different servers, and a machine that goes for good.

use murmur_proto::{AccountId, AccountInfo, LoginAsk, PlaneAsk, Reply, Request, Status};

use super::{
    super::kept::id_of,
    common::{Machine, PASSWORD},
    daemons::{ask, asks, connect, connect_again, has_problem, pair, plane_of, until_key},
    *,
};

async fn accounts(machine: &Machine) -> Vec<AccountInfo> {
    match ask(machine, PlaneAsk::Accounts).await {
        Ok(Reply::PlaneAccounts { accounts }) => accounts,
        // It is in no room any more.
        Err(_) => Vec::new(),
        other => panic!("{other:?}"),
    }
}

async fn until_accounts(machine: &Machine, names: &[&str]) -> Vec<AccountInfo> {
    let search = async {
        loop {
            let all = accounts(machine).await;
            if all
                .iter()
                .map(|one| one.name.as_str())
                .eq(names.iter().copied())
            {
                return all;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let found = tokio::time::timeout(super::common::PATIENCE, search).await;
    found.unwrap_or_else(|_| panic!("never these accounts: {names:?}"))
}

fn id(fake: &Fake) -> AccountId {
    id_of(&key(fake))
}

fn uses(address: &str) -> impl Fn(&Status) -> bool {
    move |status| {
        let plane = status.plane.as_ref();
        plane.is_some_and(|plane| plane.address == address && plane.at.is_some())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_uses_one_of_several_accounts() {
    let (fake, other) = (plane(), plane());
    let (a, b, _log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    // Of two choices at the same moment the last one counts, so the other machine knows first.
    b.until("it is in use", uses(&fake.address)).await;
    // One more changes nothing for the room, whichever machine has it first.
    ask(&b, connect(&other)).await.unwrap();
    for machine in [&a, &b] {
        machine.until("it is in use", uses(&fake.address)).await;
        let all = until_accounts(machine, &["team", "team-2"]).await;
        assert!(all[0].here && !all[1].here, "{all:?}");
        assert_eq!(all[1].address, other.address);
        machine.until("still the first", uses(&fake.address)).await;
    }

    // A name is for one account only, and the same everywhere.
    let rename = |name: &str| PlaneAsk::Rename {
        account: id(&other),
        name: name.parse().unwrap(),
    };
    let taken = ask(&a, rename("team")).await.unwrap_err();
    assert_eq!(taken, "plane.name_taken");
    ask(&a, rename("work")).await.unwrap();
    until_accounts(&b, &["team", "work"]).await;

    let change = PlaneAsk::Use {
        account: Some(id(&other)),
    };
    ask(&b, change).await.unwrap();
    for machine in [&a, &b] {
        machine.until("the other one", uses(&other.address)).await;
    }
    // The first one is only connected now, so nobody asks it.
    tokio::time::sleep(Duration::from_secs(1)).await;
    fake.seen();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(fake.seen().is_empty());

    // Its key goes everywhere, and the room has no tasks then.
    let off = PlaneAsk::Disconnect {
        account: Some(id(&other)),
    };
    ask(&a, off).await.unwrap();
    for machine in [&a, &b] {
        until_accounts(machine, &["team"]).await;
        machine.until("nothing", |s| s.plane.is_none()).await;
    }
    let unknown = PlaneAsk::Use {
        account: Some(id(&other)),
    };
    let unknown = ask(&a, unknown).await.unwrap_err();
    assert_eq!(unknown, "plane.account_unknown");
}

/// Else what one account wrote would seem to be of another one.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_key_is_for_the_same_account_only() {
    let (fake, other) = (plane(), plane());
    let (a, _b, _log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    let mut wrong = connect(&other);
    if let PlaneAsk::Connect { account, .. } = &mut wrong {
        *account = Some(id(&fake));
    }
    let refused = ask(&a, wrong).await.unwrap_err();
    assert_eq!(refused, "plane.other_account");
    assert_eq!(accounts(&a).await.len(), 1);
}

/// Nobody can take back what a machine had, so the Human hears that, and what to do.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_machine_is_removed_a_new_key_is_needed() {
    let fake = plane();
    let (a, b, _log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    until_key(&b, true).await;
    b.until("alpha asks", asks("alpha")).await;
    let both = |status: &Status| plane_of(status).keepers == ["alpha", "beta"];
    a.until("both have it", both).await;
    let remove = LoginAsk::Remove {
        machine: "beta".parse().unwrap(),
        password: Secret(PASSWORD.into()),
    };
    a.ask(Request::Login(remove)).await.unwrap();
    let is_lost = has_problem("plane.key_lost");
    let status = a.until("the key is out", is_lost).await;
    let problem = plane_of(&status).problem.unwrap();
    assert!(problem.message.contains("beta"), "{problem:?}");
    assert!(accounts(&a).await[0].problem.is_some());
    until_accounts(&b, &[]).await;
    // A new key ends that.
    ask(&a, connect_again(&fake)).await.unwrap();
    a.until("all is well", |s| plane_of(s).problem.is_none())
        .await;
    assert_eq!(accounts(&a).await[0].problem, None);
}
