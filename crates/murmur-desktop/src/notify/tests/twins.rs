//! Agents of one name on two machines, in notifications.

use super::*;

/// What is asked about a message from `builder@laptop` to `reviewer@station`.
fn asked(machines: Vec<MachineInfo>) -> String {
    let mut s = setup();
    s.notifier.set_status(&Status {
        machines,
        ..status()
    });
    s.notifier
        .notify(&Activity::ApprovalNeeded(item()))
        .unwrap();
    let title = s.fake.log().system[0].title.clone();
    title
}

#[test]
fn a_name_that_two_machines_have_is_told_in_full() {
    let title = asked(vec![
        machine(1, "laptop", "builder", "Fix login"),
        machine(2, "station", "reviewer", ""),
        machine(3, "build-box", "builder", "Fix login"),
        machine(4, "studio", "reviewer", "Reviews"),
    ]);
    assert_eq!(
        title,
        "Allow Fix login (builder@laptop) to message reviewer@station?"
    );
}

#[test]
fn a_title_that_is_only_the_name_is_not_told_twice() {
    let title = asked(vec![
        machine(1, "laptop", "builder", "builder"),
        machine(2, "station", "builder", "Second"),
    ]);
    assert_eq!(
        title,
        "Allow builder@laptop to message reviewer on station?"
    );
}
