//! Where the page is, in notifications.

use murmur_proto::{Holder, Holding, Roles};

use super::*;

fn with(main: &str, state: Holding, other: Option<&str>) -> Status {
    let main = Holder {
        machine: main.parse().unwrap(),
        is_chosen: true,
        state,
        standing_in: other.map(|name| name.parse().unwrap()),
    };
    Status {
        roles: Roles {
            main: Some(main),
            page_url: Some("http://100.64.0.1:47801/".into()),
            ..Roles::default()
        },
        popups: Popups::Simple,
        ..status()
    }
}

#[test]
fn the_human_is_told_once_where_the_page_is() {
    let mut s = setup();
    let mut told = |session: &str, status: Status| {
        s.notifier.set_roles(session, Some(&status));
        let titles = std::mem::take(&mut s.fake.log().system).into_iter();
        titles.map(|notice| notice.title).collect::<Vec<_>>()
    };
    let desk = || with("desk", Holding::Here, None);
    let laptop = |state| with("desk", state, Some("laptop"));
    for session in ["home", "work"] {
        assert!(told(session, desk()).is_empty(), "nothing is unusual");
    }
    assert!(told("home", with("desk", Holding::Missing, None)).is_empty());
    let on_laptop = ["The page is on laptop now"];
    assert_eq!(told("home", laptop(Holding::Replaced)), on_laptop);
    // The other session is behind, then says the same.
    assert!(told("work", desk()).is_empty());
    assert!(told("work", laptop(Holding::Replaced)).is_empty());
    assert!(told("home", laptop(Holding::Returning)).is_empty());
    assert_eq!(told("home", desk()), ["The page is on desk again"]);

    let moving = with("laptop", Holding::Moving, None);
    assert!(told("home", moving).is_empty());
    let moved = with("laptop", Holding::Here, None);
    assert_eq!(told("home", moved), ["laptop is your main machine now"]);
}

/// The Human may have sat down only now.
#[test]
fn a_page_that_moved_before_is_told_as_well() {
    let mut s = setup();
    let status = with("desk", Holding::Replaced, Some("laptop"));
    s.notifier.set_roles("home", Some(&status));
    let shown = s.fake.log().system.clone();
    assert_eq!(shown.len(), 1);
    assert_eq!(
        shown[0].body,
        "Your main machine desk cannot be reached. laptop stands in for it."
    );
    // Without a page nobody has to know.
    let mut s = setup();
    let mut off = status;
    off.roles.page_url = None;
    s.notifier.set_roles("home", Some(&off));
    assert!(s.fake.log().system.is_empty());
}
