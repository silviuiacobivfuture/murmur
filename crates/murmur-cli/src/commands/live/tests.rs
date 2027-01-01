use murmur_core::{MachineId, Timestamp};
use murmur_proto::{
    Ask, Delivery, Dialog, EntryId, Event, MachineInfo, Message, Permission, Role, RoleRequest,
    Sender,
};

use super::*;
use crate::look::Look;

fn entry(sequence: u64, event: Event) -> Item {
    Item {
        id: EntryId {
            author: MachineId([1; 32]),
            sequence,
        },
        machine: "laptop".parse().unwrap(),
        timestamp: Timestamp {
            millis: 1_000,
            counter: 0,
        },
        event,
        state: Some(Delivery::AwaitingApproval),
        reason: None,
        other_human: None,
        by_murmur: false,
        taken_back: false,
        by_guest: None,
    }
}

fn model(text: &str) -> Model {
    let message = Message {
        from: Sender::Agent("web".parse().unwrap()),
        to: "api@desk".parse().unwrap(),
        machine: MachineId([2; 32]),
        group: None,
        text: text.into(),
        attachments: Vec::new(),
        reply_to: None,
        hops: 1,
    };
    let ask = Ask::Permission(Permission {
        tool: "Bash".into(),
        detail: text.into(),
        is_cut: false,
    });
    let from = "web".parse().unwrap();
    let machine = |name: &str, id| MachineInfo {
        human: None,
        is_foreign: false,
        id: MachineId([id; 32]),
        name: name.parse().unwrap(),
        is_this: id == 2,
        online: true,
        round_trip_micros: None,
        queued: 0,
        agents: Vec::new(),
        facts: None,
    };
    let role = RoleRequest {
        id: EntryId {
            author: MachineId([1; 32]),
            sequence: 3,
        },
        role: Role::Main,
        from: "laptop".parse().unwrap(),
        holder: "desk".parse().unwrap(),
        to: "laptop".parse().unwrap(),
        at: 0,
        holder_accepted: false,
        receiver_accepted: false,
        is_side: true,
        is_page: false,
        holder_away: false,
    };
    let status = Status {
        room: Some("home".parse().unwrap()),
        machines: vec![machine("desk", 2), machine("laptop", 1)],
        approvals: vec![entry(1, Event::Message(message))],
        dialogs: vec![entry(2, Event::Dialog(Dialog { from, ask }))],
        role_requests: vec![role],
        ..Status::default()
    };
    Model {
        status,
        ..Model::default()
    }
}

fn draw(view: &mut View, model: &Model, size: (usize, usize)) -> String {
    let look = Look {
        color: false,
        shades: false,
        width: Some(size.0),
        now: 2_000,
        zone: jiff::tz::TimeZone::UTC,
    };
    view.settle(model);
    let lines = view.draw(&look, model, size.1);
    assert!(lines.len() <= size.1, "{lines:?}");
    for line in &lines {
        assert!(crate::text::width(line) <= size.0, "{line}");
    }
    lines.join("\n")
}

const SIZE: (usize, usize) = (60, 14);

/// Opens the thing at this place of the list.
fn opened(model: &mut Model, place: usize) -> View {
    let mut view = View::default();
    draw(&mut view, model, SIZE);
    for _ in 0..place {
        view.press(Press::Down, model);
    }
    view.press(Press::Enter, model);
    draw(&mut view, model, SIZE);
    view
}

#[test]
fn nothing_is_allowed_before_its_end_was_on_the_screen() {
    let long = "One line of it.\n".repeat(40);
    // The dialog, and the message.
    for place in [1, 2] {
        let mut model = model(&long);
        let mut view = opened(&mut model, place);
        assert!(matches!(
            view.press(Press::Char('a'), &mut model),
            Next::Stay
        ));
        assert!(model.done.as_ref().unwrap().contains("more to read"));
        // Denying is always safe.
        let next = view.press(Press::Char('d'), &mut model);
        assert!(matches!(next, Next::Answer { allow: false, .. }));
        view.press(Press::End, &mut model);
        draw(&mut view, &model, SIZE);
        let next = view.press(Press::Char('a'), &mut model);
        assert!(matches!(next, Next::Answer { allow: true, .. }));
    }
}

#[test]
fn a_machine_cannot_be_answered() {
    let mut model = model("short");
    let mut view = opened(&mut model, 3);
    for key in [Press::Char('a'), Press::Char('d'), Press::Enter] {
        assert!(matches!(view.press(key, &mut model), Next::Stay));
    }
}

#[test]
fn a_role_is_answered_only_where_that_counts() {
    // Whether it is a side, whether both accepted, and what each key does.
    for (is_side, has_both, accepts, refuses) in [
        (true, false, true, true),
        (false, false, false, true),
        (false, true, false, false),
    ] {
        let mut model = model("short");
        let request = &mut model.status.role_requests[0];
        request.is_side = is_side;
        (request.holder_accepted, request.receiver_accepted) = (has_both, has_both);
        let mut view = opened(&mut model, 2);
        draw(&mut view, &model, (100, 40));
        for (key, works) in [('a', accepts), ('d', refuses)] {
            let next = view.press(Press::Char(key), &mut model);
            assert_eq!(
                matches!(next, Next::Answer { .. }),
                works,
                "{is_side} {key}"
            );
            assert_eq!(model.done.is_none(), works);
        }
    }
    let mut model = model("short");
    let mut view = opened(&mut model, 2);
    // Too small to show all of it.
    draw(&mut view, &model, (60, 6));
    let next = view.press(Press::Char('a'), &mut model);
    assert!(matches!(next, Next::Stay));
}

#[test]
fn the_view_fits_and_keeps_what_is_chosen_visible() {
    let mut model = model("short");
    for size in [(200, 60), (80, 24), (60, 8), (44, 5), (20, 2)] {
        let mut view = View::default();
        for step in 0..5 {
            let text = draw(&mut view, &model, size);
            assert!(size.1 < 5 || text.contains('›'), "{size:?} {step}: {text}");
            view.press(Press::Down, &mut model);
        }
        view.press(Press::Enter, &mut model);
        let text = draw(&mut view, &model, size);
        assert!(size.0 < 44 || text.contains("Esc goes back"), "{text}");
        view.press(Press::Back, &mut model);
        assert!(view.open.is_none());
    }
}

#[test]
fn what_was_answered_elsewhere_closes() {
    let mut model = model("short");
    let mut view = opened(&mut model, 1);
    model.status.approvals.clear();
    draw(&mut view, &model, SIZE);
    assert!(view.open.is_none());
    let q = view.press(Press::Char('q'), &mut model);
    assert!(matches!(q, Next::Leave(0)));
    let stop = view.press(Press::Interrupt, &mut model);
    assert!(matches!(stop, Next::Leave(130)));
}

#[test]
fn changes_and_tasks_can_be_opened_and_answered() {
    use murmur_proto::{Author, Change, ChangeInfo, Mark, TaskInfo, TaskState};
    let mut model = model("short");
    model.status.role_requests.clear();
    model.status.approvals.clear();
    model.status.dialogs.clear();
    let change = ChangeInfo {
        id: EntryId {
            author: MachineId([1; 32]),
            sequence: 4,
        },
        by: Author::Agent("web".parse().unwrap()),
        machine: "laptop".parse().unwrap(),
        at: 0,
        why: String::new(),
        change: Some(Change::RoomTasks { on: true }),
        outcome: None,
        blocked: None,
    };
    let task = TaskInfo {
        key: "SHOP-1".into(),
        title: "Customers can pay".into(),
        project: "SHOP".into(),
        state: TaskState::Review,
        marks: vec![Mark::NeedsFinish],
        worker: None,
        reviewer: None,
        since: 0,
        sent: true,
        seen: String::new(),
        place: Default::default(),
    };
    model.status.changes.push(change);
    model.status.tasks.push(task);
    let size = (100, 40);
    for (place, shown, keys) in [
        (0, "Tasks: off -> on", "a allows   d denies"),
        (1, "SHOP-1", "a finishes it   d gives it back"),
    ] {
        let mut view = opened(&mut model, place);
        let text = draw(&mut view, &model, size);
        assert!(text.contains(shown) && text.contains(keys), "{text}");
        let next = view.press(Press::Char('a'), &mut model);
        assert!(matches!(next, Next::Answer { allow: true, .. }));
    }
}
