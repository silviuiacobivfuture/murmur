use super::*;

fn id(server: &str, tailnet: &str) -> NetId {
    NetId {
        server: format!("https://{server}.example"),
        tailnet: tailnet.into(),
    }
}

fn listed(name: &str, id: NetId) -> NetInfo {
    NetInfo {
        name: name.parse().unwrap(),
        id,
        machines: Vec::new(),
    }
}

fn unknown(tailnet: &str) -> SignedIn {
    SignedIn {
        tailnet: tailnet.into(),
        server: None,
    }
}

fn said(active: &[NetId], signed_in: &[SignedIn]) -> OwnNets {
    OwnNets {
        machine: MachineId([1; 32]),
        at: 5,
        active: active.to_vec(),
        signed_in: signed_in.to_vec(),
        is_told: true,
        ignored: Vec::new(),
        rooms: Vec::new(),
    }
}

#[test]
fn each_state_of_a_machine_is_told_apart() {
    let (home, work) = (id("a", "home"), id("b", "work"));
    let nets = [listed("home", home.clone()), listed("work", work.clone())];
    let on = said(
        std::slice::from_ref(&home),
        &[home.clone().into(), unknown("work")],
    );
    assert_eq!(state_of(Some(&on), &home, &nets), NetCondition::Active);
    assert_eq!(state_of(Some(&on), &work, &nets), NetCondition::SignedIn);
    let one = said(std::slice::from_ref(&home), &[home.clone().into()]);
    assert_eq!(
        state_of(Some(&one), &work, &nets),
        NetCondition::NotSignedIn
    );
    let silent = OwnNets {
        is_told: false,
        ..one
    };
    assert_eq!(state_of(Some(&silent), &work, &nets), NetCondition::NotTold);
    assert_eq!(state_of(None, &work, &nets), NetCondition::Silent);
}

/// Two servers can both have a network with one name.
#[test]
fn a_name_that_two_nets_have_proves_nothing() {
    let (one, other) = (id("a", "net"), id("b", "net"));
    let nets = [listed("one", one.clone()), listed("other", other.clone())];
    let perhaps = said(&[], &[unknown("net")]);
    assert_eq!(state_of(Some(&perhaps), &one, &nets), NetCondition::Unclear);
    let sure = said(&[], &[unknown("net"), one.clone().into()]);
    assert_eq!(state_of(Some(&sure), &one, &nets), NetCondition::SignedIn);
    assert_eq!(state_of(Some(&sure), &other, &nets), NetCondition::Unclear);
}

#[test]
fn a_new_net_is_offered_once_for_all_machines() {
    let (home, club) = (id("a", "home"), id("c", "club"));
    let nets = [listed("home", home.clone())];
    let name = |name: &str| name.parse::<Label>().unwrap();
    let all = [
        (
            name("desk"),
            said(
                std::slice::from_ref(&home),
                &[home.clone().into(), unknown("club")],
            ),
        ),
        (name("laptop"), said(std::slice::from_ref(&club), &[])),
    ];
    let new = new_nets(&all, &nets);
    assert_eq!(new.len(), 1, "{new:?}");
    assert_eq!(new[0].net, club.into(), "one of them knows the server");
    assert_eq!(new[0].machines, [name("desk"), name("laptop")]);
    assert!(!new[0].is_ignored);
    let mut all = all;
    all[0].1.ignored.push(unknown("club"));
    assert!(new_nets(&all, &nets)[0].is_ignored);
}
