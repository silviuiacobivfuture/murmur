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
#[cfg(unix)]
use murmur_proto::Status;
use murmur_proto::{Request, Secret};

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
async fn murmur_starts_a_lead_and_the_command_only_shows_it() {
    use crate::common::claude::{
        NEW, PIN, follows, leads, may_follow, offline, report, role_facts,
    };

    let (a, b, claude) = may_follow(follows()).await;
    let human = By::Human(&[], &[PIN]);
    for line in ["lead two@beta", "lead --start beta", "lead --wait"] {
        let (code, said) = murmur(&a, human, line).await;
        assert!(code != 0, "{line}: {said}");
    }
    refused(&b, By::Agent, "agents allow-start on", "cli.by_hand").await;
    done(&b, human, "agents allow-start off").await;
    let is_off = |s: &Status| role_facts(s, "beta").is_some_and(|it| !it.start_allowed);
    a.until("no permission", is_off).await;
    a.ask(offline("sa")).await.unwrap();
    a.until("it asks", |s| s.roles.lead_asks.is_some()).await;
    done(&b, human, "agents allow-start on").await;
    let key = claude.key().await;
    claude.is_running(true);
    assert!(!report(&b, NEW, &key).await.is_empty());
    a.until("it leads", leads("lead@beta")).await;
    let said = done(&a, NOBODY, "lead").await;
    assert!(
        said.contains("lead@beta") && said.contains("It is on beta, because"),
        "{said}"
    );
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
