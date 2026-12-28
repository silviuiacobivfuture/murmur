//! What happens when the orchestrator is gone, and starting a new one.

use std::time::Duration;

use murmur_core::Recipient;
use murmur_proto::{
    Ask, Closed, DialogReply, Event, Leading, Permission, Reply, Request, Sender, Status,
};
use tokio::{task::JoinHandle, time::timeout};

use crate::common::{
    Machine, PATIENCE,
    claude::{
        NEW, PIN, SHORT, failed, human, human_code, is_away, is_starting, leaderless, led, offline,
        quick, report, role_facts, start_on, turn,
    },
    items,
};

/// Must never reach a command line.
const SECRET: &str = "the launch code is 0000";

fn say(to: &str, text: &str) -> Request {
    Request::Send {
        from: Sender::User,
        to: Recipient::Agent(to.parse().unwrap()),
        text: text.into(),
        files: vec![],
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_one_takes_over_on_another_machine() {
    let (a, b, claude) = leaderless().await;
    human(&a, say("one@alpha", SECRET)).await.unwrap();
    human(&a, start_on("beta", None)).await.unwrap();
    for machine in [&a, &b] {
        machine.until("it starts", |s| is_starting(s, "beta")).await;
    }
    let shown = a.status().await.roles.leading;
    assert!(matches!(shown, Leading::Starting { machine } if machine.as_str() == "beta"));
    let again = human_code(&a, start_on("beta", None)).await;
    assert_eq!(again, "start.running");

    let key = claude.key().await;
    // Any other Claude that starts now gets nothing.
    assert_eq!(report(&b, "another-session", "").await, "");
    assert_eq!(report(&b, "another-session", "0123").await, "");
    let text = report(&b, NEW, &key).await;
    assert!(text.contains(SECRET), "{text}");
    assert!(text.contains("one@alpha"), "{text}");
    assert_eq!(report(&b, NEW, &key).await, "", "the key worked twice");
    for machine in [&a, &b] {
        let status = machine
            .until("it leads", |s| s.roles.leading == Leading::Here)
            .await;
        let leads = status.orchestrator.unwrap().to_string();
        assert_eq!(leads, "orchestrator@beta");
    }
    // The old one is told, once it is there again.
    let told = |items: &[murmur_proto::Item]| {
        items.iter().any(|item| {
            matches!(&item.event, Event::Message(message)
                if message.from == Sender::User && message.text.contains("orchestrator@beta is"))
        })
    };
    let wait = async {
        while !told(&a.receive("sa").await) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, wait).await.unwrap();

    let calls = claude.calls("--bg");
    assert_eq!(calls.len(), 1);
    for (given, is_there) in [
        ("--permission-mode default", true),
        ("start.json", true),
        (SECRET, false),
        ("bypass", false),
        ("dangerously", false),
        (&key, false),
    ] {
        assert_eq!(calls[0].contains(given), is_there, "{given:?}: {calls:?}");
    }
    assert!(claude.read("scopes").contains("--user --scope --collect"));
    let own = b.folder.path().join("data/orchestrator");
    let own = own.canonicalize().unwrap();
    assert_eq!(claude.read("folder").trim(), own.to_string_lossy());
    let settings = std::fs::read(b.folder.path().join("data/start.json")).unwrap();
    let settings: serde_json::Value = serde_json::from_slice(&settings).unwrap();
    let hook = &settings["hooks"]["PermissionRequest"][0]["hooks"][0];
    assert_eq!(hook["command"], "/opt/murmur");
    assert_eq!(hook["args"], serde_json::json!(["hook", "permission"]));
    assert!(settings["permissions"].get("allow").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_starts_that_the_human_did_not_allow() {
    let (a, b, claude) = leaderless().await;
    assert_eq!(a.code(start_on("beta", None)).await, "control.locked");
    let here = human_code(&a, start_on("alpha", None)).await;
    assert_eq!(here, "start.unsupported");
    let allow = |allowed| Request::AllowStart { allowed };
    assert_eq!(human_code(&a, allow(true)).await, "start.unsupported");
    let unknown = human_code(&a, start_on("gamma", None)).await;
    assert_eq!(unknown, "machine.unknown");

    // Orders are checked where they arrive, whoever sent them.
    let folder = b.folder.path().join("elsewhere");
    std::fs::create_dir(&folder).unwrap();
    human(&a, start_on("beta", Some(&folder))).await.unwrap();
    a.until("the reason", failed("start.folder")).await;
    let local = human_code(&b, start_on("beta", Some("/".as_ref()))).await;
    assert_eq!(local, "start.folder");

    human(&b, allow(false)).await.unwrap();
    let refused = human_code(&b, start_on("beta", None)).await;
    assert_eq!(refused, "start.not_allowed");
    a.until("no permission", |s| {
        role_facts(s, "beta").is_some_and(|f| !f.start_allowed)
    })
    .await;
    let refused = human_code(&a, start_on("beta", None)).await;
    assert_eq!(refused, "start.not_allowed");
    human(&b, allow(true)).await.unwrap();

    let unset = Request::SetPin {
        current: Some(murmur_proto::Secret(PIN.into())),
        new: None,
        password: crate::common::password(),
    };
    b.ask(unset).await.unwrap();
    assert_eq!(b.code(start_on("beta", None)).await, "start.pin_needed");
    assert!(claude.calls("--bg").is_empty(), "{}", claude.read("log"));
}

#[tokio::test(flavor = "multi_thread")]
async fn each_reason_is_shown_and_nobody_else_leads() {
    let (a, b, claude) = leaderless().await;
    for (file, code) in [
        ("logged-out", "start.not_logged_in"),
        ("no-plugin", "start.plugin_missing"),
        ("untrusted", "start.untrusted"),
        ("broken", "start.failed"),
    ] {
        claude.set(file, "");
        human(&b, start_on("beta", None)).await.unwrap();
        for machine in [&a, &b] {
            machine.until(code, failed(code)).await;
        }
        claude.unset(file);
    }
    claude.unset("claude");
    human(&b, start_on("beta", None)).await.unwrap();
    b.until("no program", failed("start.claude_missing")).await;
    assert!(
        a.status()
            .await
            .orchestrator
            .is_some_and(|one| one.agent.as_str() == "one")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_stays_silent_is_ended() {
    let (a, b, claude) = leaderless().await;
    human(&a, start_on("beta", None)).await.unwrap();
    let key = claude.key().await;
    a.until("no word from it", failed("start.silent")).await;
    claude.until_called(&format!("stop {SHORT}"), 1).await;
    // It comes too late.
    assert_eq!(report(&b, NEW, &key).await, "");
    assert!(is_away(&b.status().await));
}

/// The old one was back before the new one reported in, and the Human chose it.
#[tokio::test(flavor = "multi_thread")]
async fn a_later_choice_wins_over_one_that_starts() {
    let (a, b, claude) = leaderless().await;
    a.enable("sb", "two").await;
    human(&a, start_on("beta", None)).await.unwrap();
    let key = claude.key().await;
    let choose = Request::SetOrchestrator {
        agent: "two@alpha".parse().unwrap(),
    };
    human(&a, choose).await.unwrap();
    let is_two = |s: &Status| {
        let leads = s.orchestrator.as_ref();
        leads.is_some_and(|one| one.agent.as_str() == "two")
    };
    b.until("the choice", is_two).await;
    let request = Request::Handover {
        claude_session: NEW.into(),
        key,
    };
    assert_eq!(b.code(request).await, "start.outdated");
    claude.until_called(&format!("stop {SHORT}"), 1).await;
    let status = b.status().await;
    assert!(is_two(&status) && status.roles.leading == Leading::Here);
    let own = status.machines.iter().find(|m| m.is_this).unwrap();
    assert!(own.agents.is_empty(), "it stayed: {:?}", own.agents);
}

#[tokio::test(flavor = "multi_thread")]
async fn waiting_silences_everywhere_until_it_was_back() {
    let (a, b, _claude) = leaderless().await;
    assert_eq!(b.code(Request::WaitForOrchestrator).await, "control.locked");
    human(&b, Request::WaitForOrchestrator).await.unwrap();
    let waits = |s: &Status| matches!(s.roles.leading, Leading::Waiting { .. });
    for machine in [&a, &b] {
        machine.until("the wish to wait", waits).await;
    }
    a.ask(turn("sa", false)).await.unwrap();
    for machine in [&a, &b] {
        machine
            .until("it is back", |s| s.roles.leading == Leading::Here)
            .await;
    }
    // Both had time to notice.
    tokio::time::sleep(quick().missing).await;
    a.ask(offline("sa")).await.unwrap();
    for machine in [&a, &b] {
        machine.until("it is gone again", is_away).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_vanishes_takes_its_orchestrator_along() {
    let (mut a, b, _claude) = leaderless().await;
    a.ask(turn("sa", false)).await.unwrap();
    b.until("it is back", |s| s.roles.leading == Leading::Here)
        .await;
    a.stop().await;
    b.until("it is gone", is_away).await;
    let remove = Request::RemoveMachine {
        machine: "alpha".parse().unwrap(),
    };
    human(&b, remove).await.unwrap();
    let status = b.until("alone", |s| s.machines.len() == 1).await;
    assert!(is_away(&status), "{:?}", status.roles.leading);
}

fn asking(session: &str, key: &str) -> Request {
    Request::OpenDialog {
        claude_session: session.into(),
        key: key.into(),
        ask: Ask::Permission(Permission {
            tool: "Bash".into(),
            detail: "touch x".into(),
            is_cut: false,
        }),
    }
}

async fn hook(machine: &Machine, key: &str) -> JoinHandle<Option<DialogReply>> {
    let mut client = machine.client().await;
    let request = asking(NEW, key);
    tokio::spawn(async move {
        match client.request(&request).await.unwrap() {
            Reply::DialogAnswered { answer } => answer,
            other => panic!("unexpected {other:?}"),
        }
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_human_allows_what_the_new_one_wants_to_do() {
    let (a, b, _claude) = led().await;
    for (round, allow) in [true, false].into_iter().enumerate() {
        let waiting = hook(&b, &format!("k{round}")).await;
        let status = a.until("a permission", |s| !s.dialogs.is_empty()).await;
        let answer = Request::AnswerDialog {
            dialog: status.dialogs[0].id,
            reply: DialogReply::Allow(allow),
        };
        if allow {
            // Not even on the machine where it runs.
            assert_eq!(b.code(answer.clone()).await, "control.locked");
            assert!(!waiting.is_finished());
            human(&a, answer).await.unwrap();
        } else {
            a.ask(answer).await.unwrap();
        }
        let told = timeout(PATIENCE, waiting).await.unwrap().unwrap();
        assert_eq!(told, Some(DialogReply::Allow(allow)));
        for machine in [&a, &b] {
            machine.until("no dialog", |s| s.dialogs.is_empty()).await;
        }
    }
    // Nobody is there.
    let waiting = hook(&b, "late").await;
    let told = timeout(PATIENCE, waiting).await.unwrap().unwrap();
    assert_eq!(told, None);
    a.until("no dialog", |s| s.dialogs.is_empty()).await;
    let history = Request::History {
        before: None,
        limit: 5,
        with: None,
    };
    let ends = items(b.ask(history).await.unwrap());
    let is_expired = |item: &murmur_proto::Item| {
        matches!(
            item.event,
            Event::DialogClosed {
                how: Closed::Expired,
                ..
            }
        )
    };
    assert!(ends.iter().any(is_expired));
}

/// Without a PIN, any program could say that it is the Human.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_allowed_once_the_pin_is_gone() {
    let (a, b, _claude) = led().await;
    let waiting = hook(&b, "k").await;
    let status = a.until("a permission", |s| !s.dialogs.is_empty()).await;
    let unset = Request::SetPin {
        current: Some(murmur_proto::Secret(PIN.into())),
        new: None,
        password: crate::common::password(),
    };
    a.ask(unset).await.unwrap();
    let allow = Request::AnswerDialog {
        dialog: status.dialogs[0].id,
        reply: DialogReply::Allow(true),
    };
    assert_eq!(a.code(allow).await, "start.pin_needed");
    b.until("no PIN", |s| !s.pin_set).await;
    assert_eq!(b.code(asking(NEW, "k2")).await, "start.pin_needed");
    let told = timeout(PATIENCE, waiting).await.unwrap().unwrap();
    assert_eq!(told, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn other_claudes_are_not_asked_about_in_murmur() {
    let (a, b, _claude) = led().await;
    b.enable("sb", "two").await;
    for (machine, session) in [(&b, "sb"), (&a, "sa"), (&b, "stranger")] {
        let code = machine.code(asking(session, "k")).await;
        assert_eq!(code, "agent.not_enabled");
    }
    assert!(a.status().await.dialogs.is_empty() && b.status().await.dialogs.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_is_offered_only_if_claude_trusts_it() {
    let (a, b, claude) = leaderless().await;
    let folder = b.folder.path().join("project");
    std::fs::create_dir(&folder).unwrap();
    for (session, folder) in [("s1", folder.clone()), ("s2", "/usr".into())] {
        let enable = Request::EnableAgent {
            claude_session: session.into(),
            name: None,
            title: None,
            folder,
            switch: false,
        };
        b.ask(enable).await.unwrap();
    }
    let status = a
        .until("both folders", |s| {
            role_facts(s, "beta").is_some_and(|f| f.folders.len() == 2)
        })
        .await;
    let offered = role_facts(&status, "beta").unwrap();
    assert!(!offered.folders.contains(&"/usr".to_owned()));
    human(&a, start_on("beta", Some(&folder))).await.unwrap();
    claude.key().await;
    let used = std::path::PathBuf::from(claude.read("folder").trim());
    assert_eq!(used, folder.canonicalize().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_daemon_leaves_no_trace_of_itself_in_the_new_one() {
    let (a, _b, claude) = leaderless().await;
    human(&a, start_on("beta", None)).await.unwrap();
    claude.key().await;
    let env = claude.read("env");
    assert!(env.contains("MURMUR_SOCKET="));
    for name in [
        "INVOCATION_ID=",
        "CLAUDE_CODE_SESSION_ID=",
        "MURMUR_LAUNCHER=",
    ] {
        assert!(!env.lines().any(|line| line.starts_with(name)), "{name}");
    }
}
