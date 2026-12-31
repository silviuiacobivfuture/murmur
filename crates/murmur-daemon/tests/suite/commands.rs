//! The real command line against whole daemons: moving roles, and starting a
//! lead.

use std::{
    collections::VecDeque,
    ffi::OsString,
    io::{self, Write},
    sync::{Arc, Mutex},
};

use murmur_cli::{Ask, Env, run_with};
use murmur_client::place::Place;
use murmur_proto::{Holding, Request, Role, Secret, Status};

use crate::{
    common::{browser::Browser, pages::*, *},
    takeover::{a_while, home, nothing_asked, shown},
};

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

async fn id(machine: &Machine, role: Role) -> String {
    let id = shown(machine, role).await.id;
    let [a, b, c, ..] = id.author.0;
    // As the terminal shows it.
    format!("{a:02x}{b:02x}{c:02x}-{}", id.sequence)
}

#[tokio::test(flavor = "multi_thread")]
async fn both_machines_accept_in_a_terminal() {
    let [a, b, c] = with_page().await;
    let first = page_of(&a).await;
    let said = done(&c, NOBODY, "main beta").await;
    assert!(said.contains("Nothing moves until you accept"), "{said}");
    let request = id(&a, Role::Main).await;
    let accept = format!("requests accept {request}");
    for machine in [&b, &c] {
        shown(machine, Role::Main).await;
    }
    // Neither a third machine nor an agent has a say.
    refused(&c, NOBODY, &accept, "role.not_here").await;
    for machine in [&a, &b] {
        refused(machine, By::Agent, &accept, "cli.by_hand").await;
    }
    let said = done(&b, YES, &accept).await;
    assert!(said.contains("until you accept it on alpha too"), "{said}");
    a.until("beta accepted", |s| s.role_requests[0].receiver_accepted)
        .await;
    a_while().await;
    assert_eq!(page_of(&a).await, first);
    let said = done(&a, YES, &accept).await;
    assert!(said.contains("It moves to beta now"), "{said}");
    page_of(&b).await;
    for machine in [&a, &b, &c] {
        machine
            .until("beta is main", is("beta", Holding::Here, None))
            .await;
    }
    nothing_asked(&[&a, &b, &c]).await;
    let said = done(&a, NOBODY, "main").await;
    assert!(said.contains("Main machine  beta"), "{said}");

    done(&a, NOBODY, "lead --on gamma").await;
    let request = id(&c, Role::Lead).await;
    shown(&a, Role::Lead).await;
    for machine in [&a, &c] {
        done(machine, YES, &format!("requests accept {request}")).await;
    }
    for machine in [&a, &b, &c] {
        machine.until("gamma is home", home("gamma")).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_and_a_second_thought_leave_all_as_it_was() {
    let [a, b] = with_page().await;
    let first = page_of(&a).await;
    for word in ["deny", "withdraw"] {
        done(&a, NOBODY, "main beta").await;
        let request = id(&b, Role::Main).await;
        shown(&a, Role::Main).await;
        done(&b, YES, &format!("requests accept {request}")).await;
        done(&a, NOBODY, &format!("requests {word} {request}")).await;
        nothing_asked(&[&a, &b]).await;
    }
    refused(&a, NOBODY, "main alpha", "role.held").await;
    refused(&a, NOBODY, "main nobody", "machine.unknown").await;
    assert_eq!(page_of(&a).await, first);

    done(&b, NOBODY, "main order beta alpha").await;
    let ordered = |s: &Status| {
        s.roles
            .order
            .first()
            .is_some_and(|it| it.as_str() == "beta")
    };
    a.until("the order is known", ordered).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pin_stands_before_every_yes() {
    let [a, b] = with_page().await;
    let new = Some(Secret("4711".into()));
    let password = Some(Secret(crate::common::PASSWORD.into()));
    let set = Request::SetPin {
        current: None,
        new,
        password,
    };
    a.ask(set).await.unwrap();
    b.until("the PIN is known", |s| s.pin_set).await;
    refused(&a, By::Agent, "main beta", "control.locked").await;
    refused(&a, By::Agent, "main order beta", "control.locked").await;
    done(&a, By::Human(&[], &["4711"]), "main beta").await;
    let request = id(&b, Role::Main).await;
    shown(&a, Role::Main).await;
    let accept = format!("requests accept {request}");
    refused(&b, By::Human(&["y"], &["1111"; 3]), &accept, "pin.").await;
    assert!(!shown(&b, Role::Main).await.receiver_accepted);
    done(&b, By::Human(&["y"], &["4711"]), &accept).await;
    assert!(shown(&b, Role::Main).await.receiver_accepted);
    // A no needs none.
    done(&a, NOBODY, &format!("requests deny {request}")).await;
    nothing_asked(&[&a, &b]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn for_a_main_machine_that_is_gone_only_the_page_counts() {
    let [mut a, b] = with_page().await;
    a.stop().await;
    refused(&b, NOBODY, "main beta", "role.holder_away").await;
    page_of(&b).await;
    let phone = Browser::pair(&b, "pixel").await;
    let said = done(&b, NOBODY, "main beta").await;
    assert!(
        said.contains("only an answer on the page of beta"),
        "{said}"
    );
    let request = id(&b, Role::Main).await;
    let accept = format!("requests accept {request}");
    refused(&b, NOBODY, &accept, "role.page_only").await;
    let request = shown(&b, Role::Main).await;
    assert!(!request.receiver_accepted);
    assert_eq!(phone.answer(request.id, true).await.0, 204);
    b.until("beta is main", is("beta", Holding::Here, None))
        .await;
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
