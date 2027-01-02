use super::*;

const NOW: u64 = 100_000_000;

fn seen() -> Seen {
    Seen {
        machine: Machine::There,
        status: AgentStatus::Idle,
        since: NOW - 1_000_000,
        last: None,
        is_asking: false,
        waits: Vec::new(),
        human: None,
        now: NOW,
    }
}

fn ended(end: TurnEnd) -> Option<LastTurn> {
    Some(LastTurn { end, at: NOW - 5 })
}

fn cause(seen: &Seen) -> Option<Cause> {
    match judge(seen) {
        Judged::Not(cause, _) => Some(cause),
        Judged::Fine | Judged::Keep => None,
    }
}

fn failed(until: Option<&str>) -> TurnEnd {
    TurnEnd::Error {
        kind: "rate_limit".into(),
        until: until.map(Into::into),
    }
}

#[test]
fn the_machine_comes_before_all_else() {
    let gone = Seen {
        machine: Machine::Gone(Gone::SwitchedOff, 7),
        last: ended(failed(None)),
        is_asking: true,
        ..seen()
    };
    let why = Cause::Machine(Gone::SwitchedOff);
    assert_eq!(judge(&gone), Judged::Not(why, 7));
    let unsure = Seen {
        machine: Machine::Unsure,
        ..gone
    };
    assert_eq!(judge(&unsure), Judged::Keep);
}

#[test]
fn a_claude_that_said_it_ends_is_told_from_one_that_did_not() {
    let off = |last| Seen {
        status: AgentStatus::Offline,
        last,
        ..seen()
    };
    assert_eq!(cause(&off(ended(TurnEnd::Closed))), Some(Cause::Closed));
    assert_eq!(cause(&off(ended(TurnEnd::Gone))), Some(Cause::Ended));
    assert_eq!(cause(&off(None)), Some(Cause::Closed));
    let unknown = Seen {
        since: 0,
        ..off(None)
    };
    assert_eq!(judge(&unknown), Judged::Keep);
    // The mark stays until the next turn, but it is open again.
    let open = Seen {
        last: ended(TurnEnd::Closed),
        ..seen()
    };
    assert_eq!(judge(&open), Judged::Fine);
}

#[test]
fn a_limit_keeps_what_claude_code_said_about_its_end() {
    let until = Some("resets 3pm".to_owned());
    let limited = Seen {
        last: ended(failed(Some("resets 3pm"))),
        ..seen()
    };
    assert_eq!(cause(&limited), Some(Cause::Limit { until }));
    let unknown = Seen {
        last: ended(failed(None)),
        ..seen()
    };
    assert_eq!(cause(&unknown), Some(Cause::Limit { until: None }));
}

#[test]
fn messages_that_wait_say_what_for() {
    let waits = |state, for_ms| Seen {
        waits: vec![(state, NOW - for_ms)],
        ..seen()
    };
    assert_eq!(judge(&waits(Delivery::Ready, 1_000)), Judged::Fine);
    let quiet = waits(Delivery::Ready, PATIENT);
    assert_eq!(cause(&quiet), Some(Cause::Quiet));
    let inbox = waits(Delivery::Received, PATIENT);
    assert_eq!(cause(&inbox), Some(Cause::Inbox));
    let asks = waits(Delivery::AwaitingApproval, PATIENT);
    assert_eq!(cause(&asks), Some(Cause::Approval { human: None }));
    let theirs = Seen {
        human: Some("ann".parse().unwrap()),
        ..asks
    };
    assert!(matches!(
        cause(&theirs),
        Some(Cause::Approval { human: Some(_) })
    ));
    let busy = |for_ms| Seen {
        status: AgentStatus::Working,
        ..waits(Delivery::Ready, for_ms)
    };
    assert_eq!(judge(&busy(PATIENT)), Judged::Fine);
    assert_eq!(cause(&busy(LONG_STEP)), Some(Cause::Works));
}

#[test]
fn an_open_question_of_claude_code_is_the_cause() {
    let asks = Seen {
        is_asking: true,
        status: AgentStatus::Working,
        ..seen()
    };
    assert_eq!(cause(&asks), Some(Cause::AsksHuman));
}

fn limit(since: u64) -> Judged {
    Judged::Not(Cause::Limit { until: None }, since)
}

#[test]
fn the_same_cause_again_is_one_line_with_a_count() {
    let agent: Address = "api@desk".parse().unwrap();
    let (first, news) = step(None, limit(1), &agent, 10);
    assert_eq!((first.as_ref().unwrap().times, news), (1, News::Began));
    let (same, news) = step(first, limit(1), &agent, 20);
    assert_eq!((same.as_ref().unwrap().times, news), (1, News::None));
    // It tried again, faster than anybody looked.
    let (again, news) = step(same, limit(30), &agent, 30);
    assert_eq!((again.as_ref().unwrap().times, news), (2, News::Began));
    let (over, news) = step(again, Judged::Fine, &agent, 40);
    assert_eq!((over.as_ref().unwrap().over, news), (Some(40), News::Over));
    let (third, news) = step(over.clone(), limit(50), &agent, 50);
    let third = third.unwrap();
    assert_eq!((third.times, third.over, news), (3, None, News::Began));
    // Another cause, or much later, begins anew.
    let closed = Judged::Not(Cause::Closed, 60);
    assert_eq!(step(over.clone(), closed, &agent, 60).0.unwrap().times, 1);
    let later = 40 + KEPT;
    assert_eq!(step(over, limit(later), &agent, later).0.unwrap().times, 1);
}

#[test]
fn what_passes_by_itself_ends_without_a_word() {
    let agent: Address = "api@desk".parse().unwrap();
    let (works, _) = step(None, Judged::Not(Cause::Works, 1), &agent, 10);
    assert_eq!(step(works, Judged::Fine, &agent, 20), (None, News::None));
}

#[test]
fn more_about_a_machine_that_is_gone_is_no_second_time() {
    let agent: Address = "api@desk".parse().unwrap();
    let gone = |gone, since| Judged::Not(Cause::Machine(gone), since);
    let (first, _) = step(None, gone(Gone::Unknown, 1), &agent, 10);
    let (second, news) = step(first, gone(Gone::NoMurmur, 1), &agent, 20);
    let second = second.unwrap();
    assert_eq!((second.times, news), (1, News::None));
    assert_eq!(second.cause, Cause::Machine(Gone::NoMurmur));
}
