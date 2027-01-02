use super::*;

fn id(name: &str) -> NetId {
    NetId {
        server: format!("https://{name}.example"),
        tailnet: name.into(),
    }
}

fn label(name: &str) -> Label {
    name.parse().unwrap()
}

fn machine(number: u8) -> MachineId {
    MachineId([number; 32])
}

fn named(net: &str, name: Option<&str>, at: u64) -> NetMark {
    NetMark {
        net: id(net),
        at,
        name: name.map(label),
    }
}

fn allowed(net: &str, number: u8, allowed: bool, at: u64) -> AllowMark {
    AllowMark {
        net: id(net),
        machine: machine(number),
        at,
        allowed,
    }
}

fn marks(nets: Vec<NetMark>, allowed: Vec<AllowMark>, own: Option<&str>) -> Marks {
    Marks {
        nets,
        allowed,
        own: own.map(id),
    }
}

fn net(net: &str, name: Option<&str>) -> Write {
    Write::Net(id(net), name.map(label))
}

#[test]
fn the_first_start_takes_over_the_nets_of_all_rooms() {
    let one = marks(vec![named("a", Some("home"), 1)], vec![], Some("a"));
    let other = marks(
        vec![
            // The same net with another name, and another net with the same name.
            named("a", Some("house"), 2),
            named("b", Some("home"), 2),
        ],
        vec![],
        Some("b"),
    );
    assert_eq!(
        taken(&Marks::default(), &[one, other]),
        [net("a", Some("home")), net("b", Some("home-2"))]
    );
}

#[test]
fn a_net_that_was_taken_out_comes_back_only_with_a_room_on_it() {
    let list = marks(vec![named("a", None, 5)], vec![], None);
    let other = marks(vec![named("a", Some("home"), 9)], vec![], Some("b"));
    assert_eq!(taken(&list, std::slice::from_ref(&other)), []);
    let on_it = Marks {
        own: Some(id("a")),
        ..other
    };
    assert_eq!(taken(&list, &[on_it]), [net("a", Some("home"))]);
}

#[test]
fn rooms_that_disagree_about_a_machine_decide_nothing() {
    let nets = || vec![named("a", Some("home"), 1)];
    let list = marks(nets(), vec![], None);
    let one = marks(
        nets(),
        vec![allowed("a", 1, true, 1), allowed("a", 2, true, 1)],
        None,
    );
    let other = marks(
        nets(),
        vec![allowed("a", 1, false, 1), allowed("a", 2, true, 1)],
        None,
    );
    let writes = taken(&list, &[one.clone(), other]);
    assert_eq!(writes, [Write::Allowed(id("a"), machine(2), true)]);
    // What the Human said in the list counts more than a room.
    let said = marks(nets(), vec![allowed("a", 2, false, 1)], None);
    let writes = taken(&said, &[one]);
    assert_eq!(writes, [Write::Allowed(id("a"), machine(1), true)]);
}

#[test]
fn there_is_a_limit() {
    let nets = (0..40).map(|n| named(&format!("n{n}"), Some(&format!("n{n}")), 1));
    let room = marks(nets.collect(), vec![], None);
    assert_eq!(taken(&Marks::default(), &[room]).len(), MOST);
}

#[test]
fn a_room_gets_what_is_newer() {
    let list = marks(
        vec![
            named("a", Some("home"), 5),
            named("b", Some("work"), 5),
            named("c", None, 5),
        ],
        vec![allowed("b", 1, true, 5), allowed("c", 1, false, 5)],
        None,
    );
    let room = marks(
        vec![
            named("a", Some("house"), 1),
            named("b", Some("office"), 9),
            named("c", Some("club"), 1),
        ],
        vec![allowed("c", 1, true, 1)],
        Some("a"),
    );
    let (writes, is_later) = missing(&list, &room, 10);
    assert!(!is_later);
    assert_eq!(
        writes,
        [
            Write::Allowed(id("b"), machine(1), true),
            Write::Allowed(id("c"), machine(1), false),
            net("a", Some("home")),
            net("c", None),
        ],
        "the newer name in the room stays"
    );
}

#[test]
fn what_just_changed_elsewhere_waits_a_moment() {
    let list = marks(vec![named("a", Some("home"), 50)], vec![], None);
    assert_eq!(missing(&list, &Marks::default(), 40), (vec![], true));
    let (writes, is_later) = missing(&list, &Marks::default(), 50);
    assert_eq!((writes.len(), is_later), (1, false));
}

#[test]
fn a_room_keeps_the_net_that_it_is_on() {
    let list = marks(vec![named("a", None, 5)], vec![], None);
    let room = marks(vec![named("a", Some("home"), 1)], vec![], Some("a"));
    assert_eq!(missing(&list, &room, 10), (vec![], false));
}

#[test]
fn a_name_that_is_taken_gets_a_number() {
    let used: BTreeSet<_> = ["work", "work-2"].map(label).into();
    assert_eq!(free_name(&label("home"), &used), label("home"));
    assert_eq!(free_name(&label("work"), &used), label("work-3"));
}
