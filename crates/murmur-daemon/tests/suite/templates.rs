//! Templates with the real command line: from a file to a room, and only then to what
//! the Human allows.

use murmur_core::Policy;
use murmur_proto::Status;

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
async fn a_file_fills_a_room_and_its_wish_becomes_a_request() {
    let (a, b) = pair().await;
    a.set_pin(None, Some(PIN)).await;
    a.enable("sa", "one").await;
    write(&a, "docs.json", FILE);
    let shown = done(&a, YES, "room template import docs.json").await;
    for part in [
        "Writes the manual",
        "Explain things to new customers.",
        "Short words.",
        "2 workers. Writes a chapter each.",
        "Messages between all agents: auto",
        "This is from a file.",
        "Saved the template docs",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let again = "room template import docs.json --yes";
    refused(&a, NOBODY, again, "template.name_taken").await;
    done(&a, NOBODY, &format!("{again} --replace")).await;

    // An agent may use it. Nothing of what it wishes for counts by that.
    let said = done(&a, By::Agent, "room template use docs").await;
    assert!(
        said.contains("The room has the texts of docs now."),
        "{said}"
    );
    assert!(said.contains("It is made for 2 workers."), "{said}");
    assert!(said.contains("nothing of them counts yet"), "{said}");
    let status = b.until("the wish", |s| !s.changes.is_empty()).await;
    let settings = &status.settings;
    assert_eq!(settings.purpose.text, "Explain things to new customers.");
    assert_eq!(settings.approval, None);
    let wish = &status.changes[0];
    assert!(wish.why.contains("template docs"), "{}", wish.why);
    let yes = answer(wish.id, true, seen(wish));
    assert_eq!(b.code(yes.clone()).await, "control.locked");
    b.unlocked(PIN).await.request(&yes).await.unwrap();
    let counts = |status: &Status| status.settings.approval == Some(Policy::Auto);
    a.until("it counts", counts).await;
    // What a machine says of itself stays.
    assert_eq!(policies(&a.status().await), [Policy::Ask]);
}

#[tokio::test(flavor = "multi_thread")]
async fn templates_are_shared_as_files_without_overwriting_any() {
    let (a, _b) = pair().await;
    let all = done(&a, NOBODY, "room template").await;
    for name in ["build", "find-out", "keep-running"] {
        assert!(all.contains(name), "{all}");
    }
    done(&a, NOBODY, "room template use build").await;
    done(&a, NOBODY, "room template save mine --about Ours").await;
    let path = a.folder.path().join("mine.json");
    done(&a, NOBODY, "room template export mine mine.json").await;
    let file = std::fs::read_to_string(&path).unwrap();
    let printed = done(&a, NOBODY, "room template export mine").await;
    assert_eq!(file.trim(), printed.trim());
    refused(
        &a,
        NOBODY,
        "room template export build mine.json",
        "mine.json",
    )
    .await;
    assert_eq!(std::fs::read_to_string(&path).unwrap(), file);
    done(&a, NOBODY, "room template delete mine").await;
    done(&a, NOBODY, "room template import mine.json --yes").await;
    refused(
        &a,
        NOBODY,
        "room template delete build",
        "template.built_in",
    )
    .await;
    refused(&a, NOBODY, "room template show none", "template.unknown").await;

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
        let line = format!("room template import {name}");
        refused(&a, NOBODY, &line, reason).await;
    }
}

/// Word for word what the page sends, and the window asks the same. It goes to the real
/// daemon.
#[tokio::test(flavor = "multi_thread")]
async fn the_screens_list_use_save_and_delete_templates() {
    let [a] = with_page().await;
    a.enable("sa", "one").await;
    let page = Browser::pair(&a, "phone").await;
    let list = async || {
        let (code, answer) = page.post("asks/room", r#"{"ask":"templates"}"#).await;
        assert_eq!(code, 200, "{answer}");
        answer
    };
    let first = list().await;
    for name in ["build", "find-out", "keep-running"] {
        assert!(first.contains(&format!(r#""name":"{name}""#)), "{first}");
    }
    assert!(!first.contains(r#""built_in":false"#), "{first}");

    let begin = r#"{"ask":"use_template","from":"user","template":"build"}"#;
    let (code, answer) = page.post("asks/room", begin).await;
    assert!(code == 200 || code == 204, "{answer}");
    let settings = a.status().await.settings;
    assert!(!settings.purpose.text.is_empty());

    let save = r#"{"ask":"save_template","from":{"room":{"name":"ours","about":"Like home"}},"replace":false}"#;
    page.done("asks/room", save).await;
    let (code, answer) = page.post("asks/room", save).await;
    assert!(
        code >= 400 && answer.contains("template.name_taken"),
        "{answer}"
    );
    let saved = list().await;
    assert!(
        saved.contains("Like home") && saved.contains(r#""built_in":false"#),
        "{saved}"
    );
    // Nobody in it, whoever is in the room.
    assert!(!saved.contains("one@alpha"), "{saved}");

    let delete = |name: &str| format!(r#"{{"ask":"delete_template","name":"{name}"}}"#);
    page.done("asks/room", &delete("ours")).await;
    assert_eq!(first.lines().last(), list().await.lines().last());
    let (code, answer) = page.post("asks/room", &delete("ours")).await;
    assert!(
        code >= 400 && answer.contains("template.unknown"),
        "{answer}"
    );
    let (code, answer) = page.post("asks/room", &delete("build")).await;
    assert!(code >= 400, "{answer}");
}
