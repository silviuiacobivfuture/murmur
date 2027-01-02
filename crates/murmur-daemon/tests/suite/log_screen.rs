//! The screen of the log: who can open it, for how long, and what it says of the machines.

use std::time::Duration;

use murmur_client::{ClientError, place::Place};
use murmur_proto::*;
use tokio::time::{Instant, sleep};

use crate::common::{
    browser::Browser,
    pages::{turn as page, until_one_group},
    *,
};

fn ask(ask: LogAsk) -> Request {
    Request::Log(ask)
}

fn open(password: &str) -> Request {
    ask(LogAsk::Open {
        password: Secret(password.into()),
    })
}

fn wanted(wanted: LogWanted) -> Request {
    ask(LogAsk::Read {
        machines: Vec::new(),
        wanted,
        follow: false,
    })
}

fn read() -> Request {
    wanted(LogWanted {
        limit: 100,
        ..LogWanted::default()
    })
}

fn code(answer: Result<Reply, ClientError>) -> String {
    match answer {
        Err(ClientError::Refused(failure)) => failure.code,
        other => panic!("unexpected {other:?}"),
    }
}

fn records(answer: Result<Reply, ClientError>) -> Vec<MachineLog> {
    match answer {
        Ok(Reply::Log { machines }) => machines,
        other => panic!("unexpected {other:?}"),
    }
}

async fn look(machine: &Machine, day: bool) -> LogLook {
    match machine.ask(ask(LogAsk::Look { day })).await.unwrap() {
        Reply::LogLook(look) => look,
        other => panic!("unexpected {other:?}"),
    }
}

/// Looks until it is so.
async fn until_look(machine: &Machine, what: &str, is: impl Fn(&LogLook) -> bool) -> LogLook {
    let until = Instant::now() + PATIENCE * 2;
    loop {
        let found = look(machine, false).await;
        if is(&found) {
            return found;
        }
        assert!(Instant::now() < until, "never {what}: {found:#?}");
        sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_password_opens_the_log_for_one_connection_until_it_is_closed() {
    let (a, _b) = pair().await;
    let reads = [&open(PASSWORD), &read(), &read(), &read()];
    assert!(!records(a.ask_once(&reads).await).is_empty());
    // Another connection has nothing of it.
    assert_eq!(code(a.ask_once(&[&read()]).await), "login.password");
    let closed = [&open(PASSWORD), &ask(LogAsk::Close), &read()];
    assert_eq!(code(a.ask_once(&closed).await), "login.password");
    // A wrong password opens nothing, and closes what was open.
    let wrong = a.ask_once(&[&open("not the password")]).await;
    assert!(wrong.is_err(), "{wrong:?}");
    let after = [&open(PASSWORD), &open("not the password"), &read()];
    assert_eq!(code(a.ask_once(&after).await), "login.password");
}

/// The password that was typed to read is no password for anything else.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_log_allows_nothing_else() {
    let (a, _b) = pair().await;
    let remove = Request::RemoveMachine {
        machine: "beta".parse().unwrap(),
    };
    let answer = a.ask_once(&[&open(PASSWORD), &remove]).await;
    assert_eq!(code(answer), "login.password");
    *a.place.lock().unwrap() = Place::Terminal("other".into());
    let agents = ask(LogAsk::SetAgents { allowed: false });
    let answer = a.ask_once(&[&open(PASSWORD), &agents]).await;
    assert_eq!(code(answer), "login.needed");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_cannot_open_the_log_even_with_the_password() {
    let (a, _b) = pair().await;
    *a.place.lock().unwrap() = Place::Agent;
    assert_eq!(code(a.ask_once(&[&open(PASSWORD)]).await), "login.agent");
    let answer = a.ask_once(&[&open(PASSWORD), &read()]).await;
    assert_eq!(code(answer), "login.agent");
    let answer = a.ask_once(&[&ask(LogAsk::Look { day: true })]).await;
    assert_eq!(code(answer), "login.agent");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_reads_only_where_the_password_was_typed() {
    let (a, b) = pair().await;
    // The page closes once when the groups of the two machines become one.
    until_one_group(&[&a, &b]).await;
    page(&a, true).await;
    let phone = Browser::pair(&a, "phone").await;
    let tablet = Browser::pair(&a, "tablet").await;
    let screen = "a".repeat(48);
    let read =
        |screen: &str| format!(r#"{{"ask":"read","screen":"{screen}","wanted":{{"limit":9}}}}"#);
    let open =
        |password: &str| format!(r#"{{"ask":"open","screen":"{screen}","password":"{password}"}}"#);
    let (status, answer) = phone.post("asks/log", &open("not the password")).await;
    assert!(status >= 400, "{answer}");
    let (status, answer) = phone.post("asks/log", &read(&screen)).await;
    assert!(
        status >= 400 && answer.contains("login.password"),
        "{answer}"
    );

    phone.done("asks/log", &open(PASSWORD)).await;
    for _ in 0..2 {
        let (status, answer) = phone.post("asks/log", &read(&screen)).await;
        assert!(status == 200 && answer.contains("records"), "{answer}");
    }
    // Another page of the same phone, one without any name, and another device.
    let other = "b".repeat(48);
    for (device, screen) in [(&phone, other.as_str()), (&phone, ""), (&tablet, &screen)] {
        let (status, answer) = device.post("asks/log", &read(screen)).await;
        assert!(status >= 400 && !answer.contains("records"), "{answer}");
    }
    let close = format!(r#"{{"ask":"close","screen":"{screen}"}}"#);
    phone.done("asks/log", &close).await;
    let (status, answer) = phone.post("asks/log", &read(&screen)).await;
    assert!(
        status >= 400 && answer.contains("login.password"),
        "{answer}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_ends_at_the_time_that_was_asked_for() {
    let (a, _b) = pair().await;
    a.enable("sa", "one").await;
    let all = [&open(PASSWORD), &read()];
    let until = Instant::now() + PATIENCE;
    let own = loop {
        let found = records(a.ask_once(&all).await);
        let own = found
            .into_iter()
            .find(|one| one.machine.as_str() == "alpha");
        let own = own.unwrap();
        let (first, last) = (own.records.first(), own.records.last());
        if first.map(|one| one.at) < last.map(|one| one.at) {
            break own;
        }
        assert!(Instant::now() < until, "{own:#?}");
        sleep(Duration::from_millis(50)).await;
    };
    let limit = own.records[0].at;
    let before = wanted(LogWanted {
        until: limit,
        limit: 100,
        ..LogWanted::default()
    });
    let found = records(a.ask_once(&[&open(PASSWORD), &before]).await);
    let found = found.iter().find(|one| one.machine.as_str() == "alpha");
    let found = &found.unwrap().records;
    assert!(!found.is_empty() && found.iter().all(|one| one.at <= limit));
}

/// A record says apart what happened, why, and what to do.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_goes_says_why_and_what_to_do() {
    let (a, mut b) = pair().await;
    // It can only say goodbye to a machine that it knows.
    for machine in [&a, &b] {
        until_look(machine, "both here", |look| {
            look.machines.len() == 2 && look.machines.iter().all(|one| one.away.is_none())
        })
        .await;
    }
    b.stop().await;
    let found = until_look(&a, "beta away", |look| {
        // Its goodbye can come a moment later, and then it counts.
        let mut all = look.machines.iter().filter_map(|one| one.why.as_ref());
        all.any(|why| why.gone == Some(Gone::Stopped))
    })
    .await;
    let beta = &found.machines[1];
    assert_eq!(
        found.machines[0].machine.as_str(),
        "alpha",
        "this one first"
    );
    let why = beta.why.as_ref().unwrap();
    assert_eq!(why.gone, Some(Gone::Stopped));
    assert!(beta.is_old && beta.says.starts_with("murmur was stopped on beta"));
    assert_eq!(found.notes[0].title, "murmur was stopped on beta");

    let until = Instant::now() + PATIENCE * 4;
    loop {
        let logs = records(a.ask_once(&[&open(PASSWORD), &read()]).await);
        let own = logs.iter().find(|one| one.machine.as_str() == "alpha");
        let mut all = own.unwrap().records.iter();
        if let Some(record) = all.find(|one| one.text == "murmur was stopped on beta") {
            assert!(record.why.contains("It said so") && !record.fix.is_empty());
            break;
        }
        assert!(Instant::now() < until, "{logs:#?}");
        sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lines_begin_with_the_first_signs_and_claim_nothing_before() {
    let (a, _b) = pair().await;
    let found = until_look(&a, "own points", |look| !look.machines[0].points.is_empty()).await;
    let own = &found.machines[0];
    assert_eq!(found.until - found.from, 60 * 60 * 1000);
    assert_eq!(own.gaps.len(), 1, "{:?}", own.gaps);
    assert!(!own.gaps[0].away, "nobody knows what was before");
    let day = look(&a, true).await;
    assert_eq!(day.until - day.from, 24 * 60 * 60 * 1000);
}
