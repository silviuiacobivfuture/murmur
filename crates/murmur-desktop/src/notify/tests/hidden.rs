//! Types of notifications that the Human turned off.

use super::*;

#[test]
fn each_type_can_be_turned_off_by_itself() {
    let mut s = setup();
    let hidden = vec![NewsKind::Message, NewsKind::Received, NewsKind::TooHot];
    s.notifier.set_status(&Status { hidden, ..status() });
    let problem = |code: &str| {
        Activity::Problem(Failure {
            code: code.into(),
            message: "m".into(),
            why: "w".into(),
            fix: "f".into(),
        })
    };
    for (activity, is_shown) in [
        (Activity::ApprovalNeeded(item()), false),
        (moved(Moving::File, 10), false),
        (problem("machine.too_hot"), false),
        (problem("machine.disk_full"), true),
        (problem("clipboard.busy"), true),
    ] {
        let used = s.notifier.notify(&activity).unwrap();
        assert_eq!(!used.is_empty(), is_shown, "{activity:?}");
    }
    assert!(s.fake.log().badge.is_empty());
    assert_eq!(s.fake.log().system.len(), 2);
    // What a command tells about itself is always there.
    s.notifier.tell("Copied", "").unwrap();
    assert_eq!(s.fake.log().system.len(), 3);
}
