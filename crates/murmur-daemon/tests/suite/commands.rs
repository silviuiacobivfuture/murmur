//! The real command line against whole daemons: moving the page, and starting a
//! lead.

use std::{
    collections::VecDeque,
    ffi::OsString,
    io::{self, Write},
    sync::{Arc, Mutex},
};

use murmur_cli::{Ask, Env, run_with};
use murmur_client::place::Place;
use murmur_proto::{Request, Secret, Status};

use crate::common::{browser::Browser, pages::*, *};

#[derive(Clone, Default)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Gives these answers. A question too many is a mistake.
struct Person(VecDeque<String>);

impl Ask for Person {
    fn line(&mut self, prompt: &str) -> io::Result<Option<String>> {
        let answer = self.0.pop_front();
        Ok(Some(answer.unwrap_or_else(|| panic!("asked {prompt}"))))
    }
    fn secret(&mut self, prompt: &str) -> io::Result<Option<String>> {
        self.line(prompt)
    }
}

/// Who types a command.
#[derive(Clone, Copy)]
pub enum By<'a> {
    /// With these answers, and this PIN.
    Human(&'a [&'a str], &'a [&'a str]),
    /// Claude's own shell, on a machine with a terminal.
    Agent,
    /// A program that removed what tells of Claude Code, and has no terminal.
    Program,
}

pub const YES: By = By::Human(&["y"], &[]);
pub const NOBODY: By = By::Human(&[], &[]);

/// Its exit code, and all that it said.
async fn murmur(machine: &Machine, by: By<'_>, line: &str) -> (u8, String) {
    let said = Buffer::default();
    let person = |answers: &[&str]| {
        let answers = answers.iter().map(|answer| (*answer).to_owned());
        Some(Box::new(Person(answers.collect())) as Box<dyn Ask>)
    };
    let (answers, pins) = match by {
        By::Human(answers, pins) => (answers, pins),
        By::Agent | By::Program => (&[][..], &[][..]),
    };
    let mut env = Env {
        socket: machine.socket(),
        out: Box::new(said.clone()),
        err: Box::new(said.clone()),
        stdin: Box::new(io::empty()),
        ask: person(answers).filter(|_| !matches!(by, By::Program)),
        pin_terminal: person(pins).filter(|_| !matches!(by, By::Program)),
        out_color: false,
        err_color: false,
        width: None,
        folder: machine.folder.path().to_owned(),
        data: machine.folder.path().join("cli"),
        inside_claude: matches!(by, By::Agent),
        typed_in: None,
        ..Env::real()
    };
    let args = ["murmur"].into_iter().chain(line.split(' '));
    let code = run_with(args.map(OsString::from), Vec::new(), &mut env).await;
    let said = String::from_utf8(said.0.lock().unwrap().clone()).unwrap();
    (code, said)
}

pub async fn done(machine: &Machine, by: By<'_>, line: &str) -> String {
    let (code, said) = murmur(machine, by, line).await;
    assert_eq!(code, 0, "{line}: {said}");
    said
}

pub async fn refused(machine: &Machine, by: By<'_>, line: &str, code: &str) {
    let (exit, said) = murmur(machine, by, line).await;
    assert_ne!(exit, 0, "{line}: {said}");
    assert!(said.contains(code), "{line}: {said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_moves_with_one_command() {
    let [a, b] = with_page().await;
    let said = done(&b, NOBODY, "web").await;
    assert!(said.contains("alpha serves it"), "{said}");
    let said = done(&a, NOBODY, "web move beta").await;
    assert!(said.contains("beta serves the page from now on"), "{said}");
    until_served(&[&a, &b], "beta").await;
    done(&b, NOBODY, "web never alpha").await;
    refused(&b, NOBODY, "web never beta", "page.last_one").await;
    done(&b, NOBODY, "web move alpha").await;
    until_served(&[&a, &b], "alpha").await;
    refused(&a, NOBODY, "web move nobody", "machine.unknown").await;
    refused(&a, NOBODY, "main beta", "murmur web move beta").await;
    until_served(&[&a, &b], "alpha").await;

    let phone = Browser::pair(&a, "pixel").await;
    let said = done(&a, NOBODY, "web").await;
    assert!(said.contains("pixel signed in"), "{said}");
    done(&b, NOBODY, "web known pixel").await;
    done(&a, NOBODY, "web end pixel --yes").await;
    assert_eq!(phone.post("ended", "{}").await.0, 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pin_stands_before_moving_the_page() {
    let [a, b] = with_page().await;
    a.set_pin(None, Some("4711")).await;
    b.until("the PIN is known", |s| s.pin_set).await;
    for line in ["web move beta", "web never beta", "web end --all --yes"] {
        refused(&a, By::Agent, line, "control.locked").await;
    }
    until_served(&[&a, &b], "alpha").await;
    done(&a, By::Human(&[], &["4711"]), "web move beta").await;
    until_served(&[&a, &b], "beta").await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_is_started_and_waited_for() {
    use crate::common::claude::{NEW, PIN, is_starting, leaderless, report, role_facts};
    use murmur_proto::Leading;

    let (a, b, claude) = leaderless().await;
    let human = By::Human(&[], &[PIN]);
    done(&a, human, "lead --wait").await;
    let waits = |s: &Status| matches!(s.roles.leading, Leading::Waiting { .. });
    b.until("the Human waits", waits).await;

    let start = "lead --start beta";
    // It only asks for it. The yes to that is the Human's.
    let said = done(&a, By::Agent, start).await;
    assert!(said.contains("Nothing has changed yet."), "{said}");
    let status = a.status().await;
    assert!(status.changes.len() == 1 && !is_starting(&status, "beta"));
    refused(&b, By::Agent, "agents allow-start on", "cli.by_hand").await;
    done(&b, human, "agents allow-start off").await;
    let is_off = |s: &Status| role_facts(s, "beta").is_some_and(|it| !it.start_allowed);
    a.until("no permission", is_off).await;
    refused(&a, human, start, "start.not_allowed").await;
    done(&b, human, "agents allow-start on").await;
    let is_on = |s: &Status| role_facts(s, "beta").is_some_and(|it| it.start_allowed);
    a.until("permission", is_on).await;
    let said = done(&a, NOBODY, "agents allow-start").await;
    assert!(said.contains("beta  yes"), "{said}");

    let claude = async {
        a.until("it starts", |s| is_starting(s, "beta")).await;
        // What the agent asked for is done with that.
        a.until("nothing is asked", |s| s.changes.is_empty()).await;
        let key = claude.key().await;
        assert!(!report(&b, NEW, &key).await.is_empty());
    };
    let (said, ()) = tokio::join!(done(&a, human, start), claude);
    assert!(said.contains("The new lead is in the room now"), "{said}");
    a.until("it leads", |s| s.roles.leading == Leading::Here)
        .await;
}

/// Whoever runs it and however: nothing gets looser, and the Human is asked.
#[tokio::test(flavor = "multi_thread")]
async fn no_program_loosens_a_policy_with_a_command() {
    let [a] = with_page().await;
    a.enable("sa", "one").await;
    for has_pin in [false, true] {
        if has_pin {
            let set = Request::SetPin {
                current: None,
                new: Some(Secret("4711".into())),
                password: Some(Secret(crate::common::PASSWORD.into())),
            };
            a.ask(set).await.unwrap();
        }
        for by in [By::Agent, By::Program] {
            *a.place.lock().unwrap() = match by {
                By::Agent => Place::Agent,
                _ => Place::Nowhere,
            };
            for line in [
                "policy set auto",
                "policy set auto --json",
                "policy set inbox one@alpha",
                "policy set auto one@alpha --json",
            ] {
                let (code, said) = murmur(&a, by, line).await;
                assert!(!said.is_empty(), "{line}");
                let status = a.status().await;
                let agent = &status.machines[0].agents[0];
                let policy = agent.policy.policy;
                assert_eq!(policy, murmur_core::Policy::Ask, "{line}: {code} {said}");
            }
        }
        *a.place.lock().unwrap() = Place::Terminal("tests".into());
    }
}
