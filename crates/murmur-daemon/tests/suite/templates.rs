//! Templates with the real command line: from a file to a team, and only then to what
//! the Human allows.

use murmur_core::Policy;
use murmur_proto::{Request, Status};

use super::{
    changes::{PIN, answer, policies, seen},
    commands::{By, NOBODY, YES, done, refused},
};
use crate::common::{Machine, browser::Browser, pages::with_page, pair};

const FILE: &str = r#"{
  "murmur_template": 1,
  "name": "docs",
  "about": "Writes the manual",
  "purpose": "Explain things to new customers.",
  "rules": "Short words.",
  "roles": [{"role": "worker", "count": 2, "hint": "Writes a chapter each."}],
  "wishes": {"approval": "auto"}
}"#;

fn write(machine: &Machine, name: &str, text: &str) {
    std::fs::write(machine.folder.path().join(name), text).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_becomes_a_team_and_its_wish_a_request() {
    let (a, b) = pair().await;
    a.set_pin(None, Some(PIN)).await;
    a.enable("sa", "one").await;
    write(&a, "docs.json", FILE);
    let shown = done(&a, YES, "teams template import docs.json").await;
    for part in [
        "Writes the manual",
        "Explain things to new customers.",
        "Short words.",
        "2 workers. Writes a chapter each.",
        "Approvals in the team: auto",
        "This is from a file.",
        "Saved the template docs",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let again = "teams template import docs.json --yes";
    refused(&a, NOBODY, again, "template.name_taken").await;
    done(&a, NOBODY, &format!("{again} --replace")).await;

    // An agent may use it. Nothing of what it wishes for counts by that.
    let said = done(&a, By::Agent, "teams new manual --template docs").await;
    assert!(said.contains("Created @manual."), "{said}");
    assert!(said.contains("It is made for 2 workers."), "{said}");
    assert!(said.contains("nothing of them counts yet"), "{said}");
    let status = b.until("the wish", |s| !s.changes.is_empty()).await;
    let settings = status.teams[0].settings.as_ref().unwrap();
    assert_eq!(settings.purpose.text, "Explain things to new customers.");
    assert_eq!(settings.approval, None);
    let wish = &status.changes[0];
    assert!(wish.why.contains("template docs"), "{}", wish.why);
    let yes = answer(wish.id, true, seen(wish));
    assert_eq!(b.code(yes.clone()).await, "control.locked");
    b.unlocked(PIN).await.request(&yes).await.unwrap();
    let counts = |status: &Status| {
        let settings = status.teams.first().and_then(|team| team.settings.as_ref());
        settings.is_some_and(|settings| settings.approval == Some(Policy::Auto))
    };
    a.until("it counts", counts).await;
    assert_eq!(policies(&a.status().await), [Policy::Ask]);
    // A team of that name is there now.
    let twice = "teams new manual --template docs";
    refused(&a, NOBODY, twice, "team.name_taken").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn templates_are_shared_as_files_without_overwriting_any() {
    let (a, _b) = pair().await;
    let all = done(&a, NOBODY, "teams template").await;
    for name in ["build", "find-out", "keep-running"] {
        assert!(all.contains(name), "{all}");
    }
    done(&a, NOBODY, "teams new shop --template build").await;
    done(&a, NOBODY, "teams template save shop mine --about Ours").await;
    let path = a.folder.path().join("mine.json");
    done(&a, NOBODY, "teams template export mine mine.json").await;
    let file = std::fs::read_to_string(&path).unwrap();
    let printed = done(&a, NOBODY, "teams template export mine").await;
    assert_eq!(file.trim(), printed.trim());
    refused(
        &a,
        NOBODY,
        "teams template export build mine.json",
        "mine.json",
    )
    .await;
    assert_eq!(std::fs::read_to_string(&path).unwrap(), file);
    done(&a, NOBODY, "teams template delete mine").await;
    done(&a, NOBODY, "teams template import mine.json --yes").await;
    refused(
        &a,
        NOBODY,
        "teams template delete build",
        "template.built_in",
    )
    .await;
    refused(&a, NOBODY, "teams template show none", "template.unknown").await;

    // Whatever a file holds, it is refused before anything is shown or asked.
    write(&a, "large.json", &"x".repeat(100_000));
    write(&a, "odd.json", &FILE.replace("\"about\"", "\"members\""));
    std::fs::write(a.folder.path().join("bytes.json"), [0xff, 0xfe, 0x00]).unwrap();
    for (name, reason) in [
        ("large.json", "larger than 16 KB"),
        ("odd.json", "unknown field `members`"),
        ("bytes.json", "UTF-8"),
        ("missing.json", "missing.json"),
    ] {
        let line = format!("teams template import {name}");
        refused(&a, NOBODY, &line, reason).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_team_can_be_created_without_a_template() {
    let (a, b) = pair().await;
    done(&a, NOBODY, "teams new shop").await;
    let there = |status: &Status| status.teams.iter().any(|team| team.name.as_str() == "shop");
    b.until("the team", there).await;
}

/// Word for word what the page sends, and the window asks the same. It goes to the real
/// daemon.
#[tokio::test(flavor = "multi_thread")]
async fn the_screens_list_use_save_and_delete_templates() {
    let [a] = with_page().await;
    a.enable("sa", "one").await;
    let page = Browser::pair(&a, "phone").await;
    let list = async || {
        let (code, answer) = page.post("asks/team", r#"{"ask":"templates"}"#).await;
        assert_eq!(code, 200, "{answer}");
        answer
    };
    let first = list().await;
    for name in ["build", "find-out", "keep-running"] {
        assert!(first.contains(&format!(r#""name":"{name}""#)), "{first}");
    }
    assert!(!first.contains(r#""built_in":false"#), "{first}");

    // A team without members is there at once, so that the agents can follow.
    let begin = r#"{"ask":"from_template","from":"user","team":"shop","template":"build"}"#;
    let (code, answer) = page.post("asks/team", begin).await;
    assert!(code == 200 || code == 204, "{answer}");
    let status = a.status().await;
    let settings = status.teams[0].settings.as_ref().unwrap();
    assert!(!settings.purpose.text.is_empty() && status.teams[0].members.is_empty());
    let (code, answer) = page.post("asks/team", begin).await;
    assert!(
        code >= 400 && answer.contains("team.name_taken"),
        "{answer}"
    );
    let add = Request::SetTeam {
        team: "shop".parse().unwrap(),
        agent: "one@alpha".parse().unwrap(),
        member: true,
    };
    a.ask(add).await.unwrap();

    let save = r#"{"ask":"save_template","from":{"team":{"team":"shop","name":"ours","about":"Like @shop"}},"replace":false}"#;
    page.done("asks/team", save).await;
    let (code, answer) = page.post("asks/team", save).await;
    assert!(
        code >= 400 && answer.contains("template.name_taken"),
        "{answer}"
    );
    let saved = list().await;
    assert!(
        saved.contains("Like @shop") && saved.contains(r#""built_in":false"#),
        "{saved}"
    );
    // Nobody in it, whoever is in the team.
    assert!(!saved.contains("one@alpha"), "{saved}");

    let delete = |name: &str| format!(r#"{{"ask":"delete_template","name":"{name}"}}"#);
    page.done("asks/team", &delete("ours")).await;
    assert_eq!(first.lines().last(), list().await.lines().last());
    let (code, answer) = page.post("asks/team", &delete("ours")).await;
    assert!(
        code >= 400 && answer.contains("template.unknown"),
        "{answer}"
    );
    let (code, answer) = page.post("asks/team", &delete("build")).await;
    assert!(code >= 400, "{answer}");
}
