//! Agents that read the log, who must not, and what an agent that does not answer leaves
//! in it and in the status.

use std::{fs, time::Duration};

use murmur_client::ClientError;
use murmur_proto::*;
use tokio::time::{Instant, sleep};

use crate::common::{browser::Browser, pages::turn as page, *};

const SAID: &str = "planted-words-of-a-message";

fn records(machine: &Machine) -> Vec<LogRecord> {
    let text = fs::read_to_string(machine.folder.path().join("data/log/log.jsonl")).unwrap();
    let lines = text.lines();
    lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// A record is written a moment after it happened.
async fn until_written(machine: &Machine, words: &str) -> LogRecord {
    let until = Instant::now() + PATIENCE;
    loop {
        let all = records(machine);
        if let Some(found) = all.iter().find(|one| one.text.contains(words)) {
            return found.clone();
        }
        assert!(Instant::now() < until, "no \"{words}\" in {all:#?}");
        sleep(Duration::from_millis(50)).await;
    }
}

fn by_agent(session: &str) -> Request {
    Request::Log(LogAsk::ByAgent {
        claude_session: session.into(),
        machines: Vec::new(),
        wanted: LogWanted {
            limit: 100,
            ..LogWanted::default()
        },
    })
}

fn reaches(session: &str) -> Request {
    Request::Log(LogAsk::Reaches {
        claude_session: Some(session.into()),
    })
}

fn code(answer: Result<Reply, ClientError>) -> String {
    match answer {
        Err(ClientError::Refused(failure)) => failure.code,
        other => panic!("unexpected {other:?}"),
    }
}

/// Without any password, as an agent asks.
async fn read(machine: &Machine, session: &str) -> Vec<MachineLog> {
    match machine.ask_once(&[&by_agent(session)]).await {
        Ok(Reply::Log { machines }) => machines,
        other => panic!("unexpected {other:?}"),
    }
}

/// Both machines answer an agent of the first one.
async fn until_both(machine: &Machine, session: &str) -> Vec<MachineLog> {
    let until = Instant::now() + PATIENCE;
    loop {
        let found = read(machine, session).await;
        if found.len() == 2 && found.iter().all(|one| one.why.is_none()) {
            return found;
        }
        assert!(Instant::now() < until, "{found:#?}");
        sleep(Duration::from_millis(100)).await;
    }
}

async fn allow(machine: &Machine, allowed: bool) {
    let ask = Request::Log(LogAsk::SetAgents { allowed });
    machine.ask(ask).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_reads_all_logs_until_the_human_turns_it_off() {
    let (a, b) = pair().await;
    a.enable("sa", "one").await;
    let found = until_both(&a, "sa").await;
    assert!(found.iter().all(|one| !one.records.is_empty()));
    let read_it = until_written(&a, "one@alpha read the log of all machines").await;
    assert_eq!(read_it.part, LogPart::Login);
    assert!(matches!(
        a.ask_once(&[&reaches("sa")]).await,
        Ok(Reply::Reaches { .. })
    ));
    until_written(&a, "one@alpha read how the machines are").await;

    // On one machine, for all of them.
    allow(&b, false).await;
    a.until("the switch", |status| status.log_closed).await;
    assert_eq!(code(a.ask_once(&[&by_agent("sa")]).await), "log.closed");
    assert_eq!(code(a.ask_once(&[&reaches("sa")]).await), "log.closed");
    until_written(&a, "one@alpha wanted to read the log").await;

    allow(&a, true).await;
    b.until("the switch", |status| !status.log_closed).await;
    until_both(&a, "sa").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_claude_that_is_an_agent_here_reads_without_the_password() {
    let (a, b) = pair().await;
    a.enable("sa", "one").await;
    b.enable("sb", "two").await;
    // A Claude that nobody added, and an agent of another machine.
    for session in ["nobody", "sb", ""] {
        assert_eq!(
            code(a.ask_once(&[&by_agent(session)]).await),
            "agent.not_enabled",
            "{session}"
        );
        assert_eq!(
            code(a.ask_once(&[&reaches(session)]).await),
            "agent.not_enabled",
            "{session}"
        );
    }
    // The way of the Human still wants the password.
    let human = Request::Log(LogAsk::Read {
        machines: Vec::new(),
        wanted: LogWanted::default(),
        follow: false,
    });
    assert_eq!(code(a.ask_once(&[&human]).await), "login.password");
}

/// Who holds the phone must not read the log by naming an agent.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_cannot_pretend_to_be_an_agent() {
    let (a, _b) = pair().await;
    a.enable("sa", "one").await;
    page(&a, true).await;
    let phone = Browser::pair(&a, "phone").await;
    for ask in [
        r#"{"ask":"by_agent","claude_session":"sa","wanted":{"limit":9}}"#,
        r#"{"ask":"reaches","claude_session":"sa"}"#,
        r#"{"ask":"read","wanted":{"limit":9}}"#,
        r#"{"ask":"not_shown","failure":{"code":"x","message":"m","why":"w","fix":"f"}}"#,
    ] {
        let (status, answer) = phone.post("asks/log", ask).await;
        assert!(status >= 400, "{ask}: {answer}");
        assert!(!answer.contains("records"), "{ask}: {answer}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_is_in_the_log_without_its_words() {
    let (a, b) = pair().await;
    b.enable("sb", "two").await;
    a.until("the agent", |status| {
        status.machines.iter().any(|one| !one.agents.is_empty())
    })
    .await;
    let send = Request::Send {
        from: Sender::User,
        to: "two@beta".parse().unwrap(),
        text: SAID.into(),
        files: vec![],
        reply_to: None,
        why: SAID.into(),
        next: SAID.into(),
        together: false,
    };
    a.ask(send).await.unwrap();
    let wrote = until_written(&a, "The Human wrote to two@beta").await;
    b.until("the message", |_| true).await;
    let until = Instant::now() + PATIENCE;
    while b.receive("sb").await.is_empty() {
        assert!(Instant::now() < until, "the message never came");
        sleep(Duration::from_millis(50)).await;
    }
    let got = until_written(&b, "two@beta got the message from The Human").await;
    assert_eq!(wrote.about, got.about, "one search finds the whole way");
    for machine in [&a, &b] {
        let all = serde_json::to_string(&records(machine)).unwrap();
        assert!(!all.contains("planted-"), "{all}");
    }
}

fn ends(session: &str, working: bool, end: Option<TurnEnd>) -> Request {
    Request::Turn {
        claude_session: session.into(),
        working,
        by_user: false,
        activity: None,
        title: None,
        answer: None,
        end,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_limit_is_in_the_status_and_in_the_log_until_it_works_again() {
    let (a, b) = pair().await;
    a.enable("sa", "one").await;
    let limit = TurnEnd::Error {
        kind: "rate_limit".into(),
        until: Some("resets 5pm".into()),
    };
    a.ask(ends("sa", true, None)).await.unwrap();
    // What is so when the daemon looks first is no news.
    sleep(Duration::from_secs(1)).await;
    a.ask(ends("sa", false, Some(limit))).await.unwrap();

    let silent = |status: &Status| {
        let mut all = status.no_answers.iter();
        all.any(|one| matches!(one.cause, Cause::Limit { .. }) && one.over.is_none())
    };
    let here = a.until("the limit", silent).await;
    let there = b.until("the limit, from far", silent).await;
    for status in [here, there] {
        let one = &status.no_answers[0];
        assert_eq!(one.agent.to_string(), "one@alpha");
        assert!(one.means.contains("resets 5pm"), "{one:?}");
    }
    let record = until_written(&a, "one@alpha: Stopped: limit reached").await;
    assert_eq!(
        (record.part, record.level),
        (LogPart::Agents, LogLevel::Warning)
    );
    // Only the machine of the agent writes it down.
    let at_b = records(&b);
    assert!(!at_b.iter().any(|one| one.text.contains("limit reached")));

    a.ask(ends("sa", true, None)).await.unwrap();
    until_written(&a, "one@alpha answers again").await;
}
