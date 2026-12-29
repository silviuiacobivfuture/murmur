//! What somebody learns before a key is kept.

use murmur_proto::{PlaneAsk, Reply};

use super::{
    daemons::{ask, connect, pair},
    *,
};

#[tokio::test(flavor = "multi_thread")]
async fn a_look_at_a_key_says_what_is_wrong() {
    let fake = plane();
    {
        let mut world = fake.world.lock().unwrap();
        world
            .others
            .push(server::plane::open_project(7, "Salaries"));
    }
    let (a, _b, _log) = pair().await;
    let check = |workspace: &str, key: &str| PlaneAsk::Check {
        address: fake.address.clone(),
        key: Secret(key.into()),
        workspace: Some(workspace.into()),
    };
    let Ok(Reply::PlaneCheck(found)) = ask(&a, check("team", &fake.key)).await else {
        panic!("no answer");
    };
    assert_eq!(
        (found.version.as_str(), found.account.name.as_str()),
        ("1.4.1", "ana")
    );
    assert!(found.is_admin);
    let codes: Vec<_> = found.findings.iter().map(|one| one.code.as_str()).collect();
    assert_eq!(codes, ["plane.own_account", "plane.open_projects"]);
    let project = &found.projects[0];
    assert!(project.writes && project.connected == found.projects[1].connected);
    assert_eq!(project.review, Some(plane_id(id(24))));
    // The Human can say that this is them.
    assert!(found.people.iter().any(|one| one.id == found.account.id));
    // Nothing was kept.
    assert!(a.status().await.plane.is_none());

    assert_eq!(
        ask(&a, check("other", &fake.key)).await.unwrap_err(),
        "plane.workspace"
    );
    assert_eq!(
        ask(&a, check("team", "wrong")).await.unwrap_err(),
        "plane.key"
    );
    assert_eq!(
        ask(&a, check("team", "a b")).await.unwrap_err(),
        "plane.key_form"
    );
    let mut public = check("team", &fake.key);
    if let PlaneAsk::Check { address, .. } = &mut public {
        *address = "http://plane.example.com".into();
    }
    // Nobody finds that name, or it is in a public place. Both end before the key.
    let code = ask(&a, public).await.unwrap_err();
    assert!(
        ["plane.insecure", "plane.unreachable"].contains(&code.as_str()),
        "{code}"
    );
    // It belongs to somebody who manages the workspace, and nobody said yes to that.
    let mut unseen = connect(&fake);
    if let PlaneAsk::Connect { own_account, .. } = &mut unseen {
        *own_account = false;
    }
    assert_eq!(ask(&a, unseen).await.unwrap_err(), "plane.own_account");
    assert!(a.status().await.plane.is_none());
}
