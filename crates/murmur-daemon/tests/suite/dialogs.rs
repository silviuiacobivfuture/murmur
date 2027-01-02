//! What Claude Code asks, from the hook to the answer.

use std::{collections::BTreeMap, time::Duration};

use murmur_client::{Client, ClientError};
use murmur_daemon::Timing;
use murmur_proto::{
    Activity, Ask, Choice, Closed, DialogReply, EntryId, Event, Offer, Pick, Reply, Request,
    Secret, Status,
};
use tokio::{task::JoinHandle, time::timeout};

use crate::common::{Addresses, Machine, PASSWORD, PATIENCE, items, pair};

type Hook = JoinHandle<Result<Option<DialogReply>, ClientError>>;

fn ask() -> Ask {
    let offer = |label: &str| Offer {
        label: label.into(),
        description: String::new(),
    };
    Ask::Questions(vec![Choice {
        text: "Which colours?".into(),
        header: "Colour".into(),
        options: vec![offer("Red, dark"), offer("Blue")],
        several: true,
    }])
}

fn picks(options: &[u8]) -> DialogReply {
    DialogReply::Picks(vec![Pick {
        options: options.to_vec(),
        ..Pick::default()
    }])
}

fn opening(claude: &str, key: &str) -> Request {
    Request::OpenDialog {
        claude_session: claude.into(),
        key: key.into(),
        ask: ask(),
    }
}

/// Waits as the hook does. Aborting it is what the end of the hook looks like.
async fn hook(machine: &Machine, claude: &str, key: &str) -> Hook {
    let mut client = machine.client().await;
    let request = opening(claude, key);
    tokio::spawn(async move {
        match client.request(&request).await? {
            Reply::DialogAnswered { answer } => Ok(answer),
            other => panic!("unexpected {other:?}"),
        }
    })
}

async fn told(hook: Hook) -> Option<DialogReply> {
    let ended = timeout(PATIENCE, hook).await.expect("the hook still waits");
    ended.unwrap().unwrap()
}

fn done(claude: &str, answer: &str) -> Request {
    let answers = [("Which colours?".to_owned(), answer.to_owned())];
    Request::DialogDone {
        claude_session: claude.into(),
        ask: ask(),
        answers: answers.into_iter().collect(),
    }
}

fn turn(working: bool, by_user: bool, activity: Option<&str>) -> Request {
    Request::Turn {
        claude_session: "sa".into(),
        working,
        by_user,
        activity: activity.map(Into::into),
        title: None,
        answer: None,
        end: None,
    }
}

fn answer(dialog: EntryId, reply: DialogReply) -> Request {
    Request::AnswerDialog { dialog, reply }
}

fn is_asked(status: &Status) -> bool {
    !status.dialogs.is_empty()
}

async fn asked(machine: &Machine) -> EntryId {
    machine.until("a dialog", is_asked).await.dialogs[0].id
}

async fn nothing_asked(machine: &Machine) {
    machine.until("no dialog", |s| !is_asked(s)).await;
}

/// How dialogs ended, newest first.
async fn ends(machine: &Machine) -> Vec<Closed> {
    let request = Request::History {
        before: None,
        limit: 50,
        with: None,
    };
    let all = items(machine.ask(request).await.unwrap()).into_iter();
    all.filter_map(|item| match item.event {
        Event::DialogClosed { how, .. } => Some(how),
        _ => None,
    })
    .collect()
}

async fn until_ended(machine: &Machine, expected: Closed) {
    let search = async {
        while ends(machine).await.first() != Some(&expected) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let found = timeout(PATIENCE, search).await;
    assert!(
        found.is_ok(),
        "{:?} is not {expected:?}",
        ends(machine).await
    );
}

/// `alpha` with an enabled agent, and `beta`.
async fn agents() -> (Machine, Machine) {
    let (a, b) = pair().await;
    a.enable("sa", "One").await;
    (a, b)
}

/// As `Machine::start_timed`, so that a test need not wait for a minute.
async fn hurry(machine: &mut Machine, reclaim: Duration) {
    machine.stop().await;
    machine.timing = Timing {
        reclaim,
        ..Timing::default()
    };
    machine.resume().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_is_answered_from_another_machine() {
    let (a, b) = agents().await;
    let waiting = hook(&a, "sa", "k").await;
    let id = asked(&b).await;
    assert!(a.status().await.questions.is_empty());
    let unfit = b.code(answer(id, picks(&[]))).await;
    assert_eq!(unfit, "dialog.invalid");
    b.ask(answer(id, picks(&[0, 1]))).await.unwrap();
    assert_eq!(told(waiting).await, Some(picks(&[0, 1])));
    for machine in [&a, &b] {
        nothing_asked(machine).await;
        let late = machine.code(answer(id, picks(&[0]))).await;
        assert_eq!(late, "dialog.closed");
    }
    // Claude confirms what it got, which changes nothing.
    a.ask(done("sa", "\"Red, dark\", Blue")).await.unwrap();
    until_ended(&b, ends(&a).await[0]).await;
    assert!(matches!(ends(&a).await[..], [Closed::Murmur(by)] if by.author != id.author));
}

#[tokio::test(flavor = "multi_thread")]
async fn two_answers_at_once_agree_everywhere() {
    let (a, b) = agents().await;
    for round in 0..5 {
        let waiting = hook(&a, "sa", &format!("k{round}")).await;
        let id = asked(&a).await;
        b.until("the same dialog", |s| {
            s.dialogs.first().is_some_and(|d| d.id == id)
        })
        .await;
        let (here, there) = tokio::join!(
            a.ask(answer(id, picks(&[0]))),
            b.ask(answer(id, picks(&[1])))
        );
        assert!(here.is_ok() || there.is_ok());
        let got = told(waiting).await.unwrap();
        let end = ends(&a).await[0];
        let Closed::Murmur(by) = end else {
            panic!("ended as {end:?}")
        };
        let expected = if by.author == id.author { 0 } else { 1 };
        assert_eq!(got, picks(&[expected]));
        until_ended(&b, end).await;
        nothing_asked(&b).await;
        let text = ["\"Red, dark\"", "Blue"][usize::from(expected)];
        a.ask(done("sa", text)).await.unwrap();
        assert_eq!(ends(&a).await.len(), round + 1);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_terminal_can_be_first() {
    let (a, b) = agents().await;
    let waiting = hook(&a, "sa", "k").await;
    asked(&b).await;
    a.ask(done("sa", "Blue")).await.unwrap();
    assert_eq!(told(waiting).await, None);
    until_ended(&b, Closed::Terminal).await;
    nothing_asked(&b).await;

    // Both at once: Claude got the one from the terminal, whatever murmur sent.
    let waiting = hook(&a, "sa", "k2").await;
    let id = asked(&b).await;
    b.ask(answer(id, picks(&[0]))).await.unwrap();
    assert!(told(waiting).await.is_some());
    a.ask(done("sa", "Blue")).await.unwrap();
    until_ended(&b, Closed::Terminal).await;
    // A question that nobody knows of is nothing to complain about.
    a.ask(done("sa", "Blue")).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dialog_ends_with_what_asked_it() {
    let (a, b) = agents().await;
    let waiting = hook(&a, "sa", "gone").await;
    asked(&b).await;
    waiting.abort();
    until_ended(&b, Closed::Cancelled).await;

    let turn_ended = turn(false, false, Some("Interrupted by the Human"));
    let offline = Request::AgentOffline {
        claude_session: "sa".into(),
    };
    let dismiss = Request::DismissAgent {
        agent: "one@alpha".parse().unwrap(),
        next: None,
    };
    let requests = [turn_ended, turn(true, true, None), offline, dismiss];
    for (round, request) in requests.into_iter().enumerate() {
        let waiting = hook(&a, "sa", &format!("k{round}")).await;
        asked(&a).await;
        // These say only that the agent is still there.
        for same in [turn(false, false, Some("")), turn(true, false, None)] {
            a.ask(same).await.unwrap();
        }
        assert!(is_asked(&a.status().await) && !waiting.is_finished());
        a.ask(request).await.unwrap();
        assert_eq!(told(waiting).await, None);
        nothing_asked(&a).await;
        assert_eq!(ends(&a).await[..], vec![Closed::Cancelled; round + 2]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hook_takes_up_its_dialog_after_a_restart() {
    let (mut a, b) = agents().await;
    let kept = hook(&a, "sa", "kept").await;
    let id = asked(&b).await;
    hurry(&mut a, Duration::from_secs(4)).await;
    assert!(kept.await.unwrap().is_err(), "the hook did not notice");
    let kept = hook(&a, "sa", "kept").await;
    // Long enough for the one that nobody waits for to be closed.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(a.status().await.dialogs[0].id, id, "it was asked again");
    assert_eq!(a.status().await.dialogs.len(), 1);
    b.ask(answer(id, picks(&[1]))).await.unwrap();
    assert_eq!(told(kept).await, Some(picks(&[1])));

    // The answer got lost on its way to the hook.
    let again = hook(&a, "sa", "kept").await;
    assert_eq!(told(again).await, Some(picks(&[1])));
    assert_eq!(ends(&a).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dialog_that_nobody_reclaims_is_closed() {
    let (mut a, b) = agents().await;
    let lost = hook(&a, "sa", "lost").await;
    asked(&b).await;
    hurry(&mut a, Duration::from_millis(500)).await;
    assert!(lost.await.unwrap().is_err());
    until_ended(&b, Closed::Cancelled).await;
    nothing_asked(&b).await;
    // If its hook comes after all, Claude still asks, so it can be answered.
    let late = hook(&a, "sa", "lost").await;
    let id = asked(&b).await;
    b.ask(answer(id, picks(&[0]))).await.unwrap();
    assert_eq!(told(late).await, Some(picks(&[0])));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hook_that_comes_twice_is_served_once() {
    let (a, _b) = agents().await;
    let first = hook(&a, "sa", "same").await;
    let id = asked(&a).await;
    let second = hook(&a, "sa", "same").await;
    // Its end must not withdraw what the other one waits for.
    assert_eq!(told(first).await, None);
    assert_eq!(asked(&a).await, id);
    a.ask(answer(id, picks(&[1]))).await.unwrap();
    assert_eq!(told(second).await, Some(picks(&[1])));
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_changes_for_a_claude_that_is_not_enabled() {
    // Alone, since screens also look again when another machine says its version,
    // which can be a moment after both are online.
    let addresses = Addresses::default();
    let a = Machine::start(&addresses).await;
    a.create("alpha").await;
    a.enable("sa", "One").await;
    let mut screen: Client = a.client().await;
    screen.request(&Request::Subscribe).await.unwrap();
    // What beta writes when it joins can still be on its way, and is told as well.
    let rest = async {
        while timeout(Duration::from_millis(500), screen.next())
            .await
            .is_ok()
        {}
    };
    timeout(PATIENCE, rest).await.expect("no rest");
    let before = ends(&a).await.len();
    for request in [opening("stranger", "k"), opening("", "k")] {
        assert_eq!(a.code(request).await, "agent.not_enabled");
    }
    a.ask(done("stranger", "Blue")).await.unwrap();
    // Not even a screen was told to look again.
    let told = timeout(Duration::from_millis(500), async {
        loop {
            let reply = screen.next().await.unwrap();
            if reply == Reply::Activity(Activity::HistoryChanged) {
                return;
            }
        }
    });
    assert!(told.await.is_err(), "a stranger's question left a trace");
    assert_eq!(ends(&a).await.len(), before);
    let b = Machine::start(&addresses).await;
    b.join("beta", PASSWORD).await.unwrap();
    b.until("the agent", |s| {
        s.machines.iter().any(|m| !m.agents.is_empty())
    })
    .await;
    assert!(!is_asked(&a.status().await) && !is_asked(&b.status().await));
    // It cannot end those of others either.
    let waiting = hook(&a, "sa", "k").await;
    asked(&a).await;
    a.ask(done("stranger", "Blue")).await.unwrap();
    assert!(is_asked(&a.status().await) && !waiting.is_finished());
}

#[tokio::test(flavor = "multi_thread")]
async fn answering_needs_the_pin_and_asking_does_not() {
    let (a, _b) = agents().await;
    let pin = || Secret("4071".into());
    let set = Request::SetPin {
        current: None,
        new: Some(pin()),
        password: crate::common::password(),
    };
    a.ask(set).await.unwrap();
    let waiting = hook(&a, "sa", "k").await;
    let id = asked(&a).await;
    let mut client = a.client().await;
    let refused = client.request(&answer(id, picks(&[0]))).await.unwrap_err();
    assert_eq!(refused.failure().code, "control.locked");
    assert!(is_asked(&a.status().await) && !waiting.is_finished());
    let unlock = Request::Unlock { pin: pin() };
    client.request(&unlock).await.unwrap();
    client.request(&answer(id, picks(&[0]))).await.unwrap();
    assert_eq!(told(waiting).await, Some(picks(&[0])));
}

/// What Claude Code says about an answer in another form than expected must not
/// turn an answer from murmur into one from the terminal.
#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_form_of_the_answer_corrects_nothing() {
    let (a, _b) = agents().await;
    let waiting = hook(&a, "sa", "k").await;
    let id = asked(&a).await;
    a.ask(answer(id, picks(&[1]))).await.unwrap();
    told(waiting).await;
    let unclear = Request::DialogDone {
        claude_session: "sa".into(),
        ask: ask(),
        answers: BTreeMap::new(),
    };
    a.ask(unclear).await.unwrap();
    assert!(matches!(ends(&a).await[..], [Closed::Murmur(_)]));
}
