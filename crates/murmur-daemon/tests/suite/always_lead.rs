//! A room always has a lead: who takes over when it is gone, that only one Claude starts
//! for it, and what happens when the old one comes back.

use std::time::Duration;

use murmur_daemon::Timing;
use murmur_proto::{Event, Leading, Reply, Request, RoomAsk, Secret, Sender, ShownNotes, Status};
use tokio::time::{sleep, timeout};

use crate::common::{
    Machine, PATIENCE,
    claude::{Claude, NEW, PIN, human, leads, offline, quick, report, role_facts, turn},
    items, pair,
};

const TAKES: Duration = Duration::from_millis(1_500);

fn takes() -> Timing {
    Timing {
        lead_takes: TAKES,
        lead_settles: Duration::from_millis(300),
        // One start is all that most of these tests may see.
        lead_again: Duration::from_secs(600),
        ..quick()
    }
}

/// `one` on alpha leads. Beta can start a Claude. Nothing is allowed yet.
async fn room() -> (Machine, Machine, Claude) {
    let (mut a, mut b) = pair().await;
    let claude = Claude::install(&mut b, takes()).await;
    a.stop().await;
    a.timing = takes();
    a.resume().await;
    a.enable("sa", "one").await;
    b.until("the lead", |s| s.lead.is_some()).await;
    (a, b, claude)
}

async fn set_pin(machine: &Machine) {
    let set = Request::SetPin {
        current: None,
        new: Some(Secret(PIN.into())),
        password: crate::common::password(),
    };
    machine.ask(set).await.unwrap();
}

async fn allow(machine: &Machine) {
    machine.until("the PIN", |s| s.pin_set).await;
    let allow = Request::AllowStart { allowed: true };
    human(machine, allow).await.unwrap();
}

/// As `room`, and murmur may start a Claude on beta.
async fn allowed() -> (Machine, Machine, Claude) {
    let (a, b, claude) = room().await;
    set_pin(&a).await;
    allow(&b).await;
    a.until("permission", |s| {
        role_facts(s, "beta").is_some_and(|facts| facts.start_allowed)
    })
    .await;
    (a, b, claude)
}

fn missing(status: &Status) -> Option<&str> {
    match &status.roles.leading {
        Leading::Away { missing, .. } => missing.as_deref(),
        _ => None,
    }
}

/// Reads what an agent gets until `text` is in it.
async fn until_told(machine: &Machine, session: &str, text: &str) -> String {
    let wait = async {
        loop {
            for item in machine.receive(session).await {
                if let Event::Message(message) = item.event
                    && message.text.contains(text)
                {
                    return message.text;
                }
            }
            sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, wait).await.expect("nothing was said")
}

async fn notes(
    machine: &Machine,
    from: Sender,
    text: Option<&str>,
) -> Result<Vec<ShownNotes>, String> {
    let ask = Request::Room(RoomAsk::LeadNotes {
        from,
        text: text.map(Into::into),
    });
    match machine.ask(ask).await {
        Ok(Reply::LeadNotes { notes }) => Ok(notes),
        Ok(other) => panic!("unexpected {other:?}"),
        Err(error) => Err(error.failure().code),
    }
}

fn agent(name: &str) -> Sender {
    Sender::Agent(name.parse().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn murmur_starts_one_lead_and_the_old_one_steps_down() {
    let (a, b, claude) = allowed().await;
    notes(&a, agent("one"), Some("Ann wants cards first."))
        .await
        .unwrap();
    a.ask(offline("sa")).await.unwrap();
    let key = claude.key().await;
    claude.is_running(true);
    let text = report(&b, NEW, &key).await;
    assert!(text.contains("Ann wants cards first."), "{text}");
    for machine in [&a, &b] {
        let status = machine.until("the new one", leads("lead@beta")).await;
        let change = status.roles.lead_change.unwrap();
        assert!(change.started);
        assert_eq!(change.before.to_string(), "one@alpha");
    }
    // The old one is back, and hands over what it knows.
    a.ask(turn("sa", false)).await.unwrap();
    let told = until_told(&a, "sa", "you do not lead any more").await;
    assert!(told.contains("lead@beta leads"), "{told}");
    notes(&a, agent("one"), Some("Ann said yes."))
        .await
        .unwrap();
    sleep(TAKES * 2).await;
    assert!(leads("lead@beta")(&a.status().await));
    assert_eq!(claude.calls("--bg").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_free_agent_follows_where_nothing_may_start() {
    let (a, b, claude) = room().await;
    b.enable("sb", "two").await;
    b.ask(turn("sb", false)).await.unwrap();
    a.until("two", |s| {
        let all = s.machines.iter().flat_map(|one| &one.agents);
        all.count() == 2
    })
    .await;
    a.ask(offline("sa")).await.unwrap();
    for machine in [&a, &b] {
        let status = machine.until("two leads", leads("two@beta")).await;
        assert!(!status.roles.lead_change.unwrap().started);
    }
    until_told(&b, "sb", "You are the lead now").await;
    assert!(claude.calls("--bg").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_machine_of_the_lead_is_off_and_comes_back() {
    let (mut a, b, claude) = room().await;
    b.enable("sb", "two").await;
    b.ask(turn("sb", false)).await.unwrap();
    a.until("two", |s| {
        s.machines.iter().all(|one| !one.agents.is_empty())
    })
    .await;
    a.stop().await;
    let status = b.until("two leads", leads("two@beta")).await;
    let words = status.roles.lead_change.unwrap().words;
    assert!(words.contains("alpha cannot be reached"), "{words}");
    a.resume().await;
    a.ask(turn("sa", false)).await.unwrap();
    a.until("they agree", leads("two@beta")).await;
    until_told(&a, "sa", "you do not lead any more").await;
    assert!(claude.calls("--bg").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_short_sleep_changes_nothing() {
    let (a, b, claude) = allowed().await;
    b.enable("sb", "two").await;
    for _ in 0..3 {
        a.ask(offline("sa")).await.unwrap();
        b.until("it is away", |s| !leads("one@alpha")(s)).await;
        sleep(TAKES / 3).await;
        a.ask(turn("sa", false)).await.unwrap();
        b.until("it is back", leads("one@alpha")).await;
    }
    sleep(TAKES * 2).await;
    assert!(leads("one@alpha")(&b.status().await));
    assert!(claude.calls("--bg").is_empty());
}

/// As after a power cut: nobody saw that the lead was gone, so nothing starts.
#[tokio::test(flavor = "multi_thread")]
async fn all_machines_off_and_back_start_nothing_while_the_lead_is_there() {
    let (mut a, mut b, claude) = allowed().await;
    a.stop().await;
    b.stop().await;
    sleep(TAKES * 2).await;
    b.resume().await;
    a.resume().await;
    a.ask(turn("sa", false)).await.unwrap();
    for machine in [&a, &b] {
        machine.until("it leads again", leads("one@alpha")).await;
    }
    sleep(TAKES * 2).await;
    assert!(leads("one@alpha")(&b.status().await));
    assert!(claude.calls("--bg").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn it_says_what_is_missing_if_nobody_can_lead() {
    let (a, b, claude) = room().await;
    a.ask(offline("sa")).await.unwrap();
    for machine in [&a, &b] {
        let status = machine
            .until("what is missing", |s| missing(s).is_some())
            .await;
        let words = missing(&status).unwrap();
        assert!(words.contains("murmur pin set"), "{words}");
    }
    // With a PIN, the permission is next.
    set_pin(&a).await;
    b.until("the next one", |s| {
        missing(s).is_some_and(|words| words.contains("allow-start"))
    })
    .await;
    assert!(claude.calls("--bg").is_empty());
    allow(&b).await;
    claude.until_called("--bg", 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_in_the_middle_starts_no_second_one() {
    let (a, mut b, claude) = allowed().await;
    a.ask(offline("sa")).await.unwrap();
    claude.until_called("--bg", 1).await;
    b.stop().await;
    b.resume().await;
    b.until("it gives up", |s| missing(s).is_some()).await;
    sleep(TAKES * 3).await;
    assert_eq!(claude.calls("--bg").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_fails_gives_the_lead_to_a_free_agent() {
    let (a, b, claude) = allowed().await;
    b.enable("sb", "two").await;
    claude.set("broken", "");
    a.ask(offline("sa")).await.unwrap();
    // It is busy, so murmur tries to start one first.
    claude.until_called("--bg", 1).await;
    b.ask(turn("sb", false)).await.unwrap();
    b.until("two leads", leads("two@beta")).await;
    sleep(TAKES * 2).await;
    assert_eq!(claude.calls("--bg").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn of_two_machines_only_one_starts_a_claude() {
    let (mut a, b, claude) = allowed().await;
    let other = Claude::install(&mut a, takes()).await;
    a.ask(turn("sa", false)).await.unwrap();
    allow(&a).await;
    b.until("both may", |s| {
        let may = |name| role_facts(s, name).is_some_and(|facts| facts.start_allowed);
        may("alpha") && may("beta")
    })
    .await;
    a.ask(offline("sa")).await.unwrap();
    a.until("it starts", |s| {
        matches!(s.roles.leading, Leading::Starting { .. })
    })
    .await;
    sleep(TAKES).await;
    let all = claude.calls("--bg").len() + other.calls("--bg").len();
    assert_eq!(all, 1);
}

/// The one that takes over is gone itself before it leads.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_dies_is_taken_over() {
    let (a, mut b, claude) = allowed().await;
    a.enable("sc", "web").await;
    a.ask(offline("sa")).await.unwrap();
    claude.until_called("--bg", 1).await;
    b.stop().await;
    a.ask(turn("sc", false)).await.unwrap();
    a.until("web leads", leads("web@alpha")).await;
    b.resume().await;
    b.until("they agree", leads("web@alpha")).await;
    // What was still starting there leads nothing now.
    let key = claude.key().await;
    report(&b, NEW, &key).await;
    sleep(TAKES).await;
    assert!(leads("web@alpha")(&a.status().await));
    assert_eq!(claude.calls("--bg").len(), 1);
}

/// An agent that only says that it leads gets nothing by that.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_makes_itself_the_lead() {
    let (a, b, _claude) = room().await;
    b.enable("sb", "two").await;
    let refused = notes(&b, agent("two"), Some("I lead now.")).await;
    assert_eq!(refused.unwrap_err(), "lead.not_leading");
    // Also not under the name of the lead, from another machine.
    assert!(notes(&b, agent("one"), Some("I lead now.")).await.is_err());
    assert!(notes(&a, Sender::User, None).await.unwrap().is_empty());
    sleep(TAKES).await;
    assert!(leads("one@alpha")(&a.status().await));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_room_gets_its_lead_at_once() {
    let addresses = crate::common::Addresses::default();
    let mut a = Machine::start(&addresses).await;
    let claude = Claude::install(&mut a, takes()).await;
    a.create("alpha").await;
    set_pin(&a).await;
    allow(&a).await;
    let key = claude.key().await;
    claude.is_running(true);
    report(&a, NEW, &key).await;
    a.until("it leads", leads("lead@alpha")).await;
    sleep(TAKES).await;
    assert_eq!(claude.calls("--bg").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_with_an_agent_starts_no_first_lead() {
    let addresses = crate::common::Addresses::default();
    let mut a = Machine::start(&addresses).await;
    let claude = Claude::install(&mut a, takes()).await;
    a.create("alpha").await;
    a.enable("sa", "one").await;
    set_pin(&a).await;
    allow(&a).await;
    sleep(TAKES * 2).await;
    assert!(claude.calls("--bg").is_empty());
    assert!(
        items(
            a.ask(Request::Receive {
                claude_session: "sa".into()
            })
            .await
            .unwrap()
        )
        .is_empty()
    );
}
