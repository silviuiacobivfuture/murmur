//! The texts that tell agents how to work, from a phone: every request of the page, for
//! agents on the machine that serves it and on another one.

use murmur_proto::*;
use serde_json::{Value, json};

use super::contexts::{agent, until_agent, until_text};
use crate::common::{claude::*, pages::with_page, phone::*, *};

const ANSWER: &str = r#"{"is_error":false,"structured_output":{"text":"Test it.","note":"Done."}}"#;

/// The answer of the page, which has to be a good one.
async fn ask(phone: &Browser, ask: Value) -> Value {
    let (code, answer) = phone.post("/api/asks/context", &ask.to_string()).await;
    assert!(matches!(code, 200 | 204), "{ask}: {answer}");
    let text = answer
        .split_once("\r\n\r\n")
        .map_or(answer.as_str(), |(_, body)| body);
    serde_json::from_str(text).unwrap_or(Value::Null)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_does_all_with_the_texts_of_agents_on_every_machine() {
    let [a, mut b] = with_page().await;
    // Only `beta` has a Claude, which writes for the page of `alpha`.
    let claude = Claude::install(&mut b, quick()).await;
    claude.set("choice", ANSWER);
    a.enable("sa", "one").await;
    b.enable("sb", "two").await;
    until_agent(&a, "two").await;
    a.until("both online", all_online(2)).await;
    let phone = Browser::pair(&a, "pixel").await;

    let two = json!({"agent": "two", "machine": "beta"});
    for of in [json!("global"), json!("room"), json!({"agent": two})] {
        let set = |text: &str, over: &Value| json!({"ask": "set", "from": "user", "of": of, "text": text, "over": over});
        ask(&phone, set("First", &json!(""))).await;
        let now = ask(&phone, json!({"ask": "show", "of": of})).await;
        assert_eq!(now["versions"][0]["text"], "First", "{now}");
        assert_eq!(now["may_write"], true);
        ask(&phone, set("Second", &now["versions"][0]["id"])).await;
        // Written by somebody who saw the first one only.
        let old = set("Lost", &now["versions"][0]["id"]).to_string();
        let (code, answer) = phone.post("/api/asks/context", &old).await;
        assert!(
            code != 200 && answer.contains("context.changed"),
            "{answer}"
        );
        let back = json!({"ask": "back", "of": of, "version": now["versions"][0]["id"]});
        ask(&phone, back).await;
        let now = ask(&phone, json!({"ask": "show", "of": of})).await;
        assert_eq!(now["versions"][0]["text"], "First", "{now}");
        assert_eq!(now["versions"][1]["text"], "Second", "{now}");
    }
    // They count on the other machine as well.
    until_text(&b, ContextOf::Global, "First").await;
    until_text(&b, agent("two@beta"), "First").await;
    ask(&phone, json!({"ask": "subagents", "on": true})).await;
    let read = ask(&phone, json!({"ask": "as_read", "agent": two})).await;
    assert_eq!(read["parts"].as_array().map(Vec::len), Some(3), "{read}");
    assert_eq!(read["subagents"], true);

    // An agent on the other machine proposes, and the phone answers.
    let propose = ContextAsk::Propose {
        from: Sender::Agent("two".parse().unwrap()),
        of: agent("two@beta"),
        way: ContextWay::Add,
        text: "And third".into(),
        why: "It helps".into(),
    };
    b.ask(Request::Context(propose)).await.unwrap();
    let proposal = loop {
        let all = ask(&phone, json!({"ask": "proposals"})).await;
        if let Some(one) = all["proposals"].get(0) {
            break one.clone();
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    assert_eq!(proposal["result"], "First\n\nAnd third");
    let yes = json!({"ask": "accept", "id": proposal["id"], "over": proposal["over"],
        "note": "Good"});
    ask(&phone, yes).await;
    until_text(&b, agent("two@beta"), "First\n\nAnd third").await;

    let help = json!({"ask": "help", "id": "h", "of": "global", "text": "First",
        "wish": "about tests"});
    // To run a Claude on another machine needs a PIN, which this room does not have.
    let look = json!({"ask": "help", "id": "l", "of": {"agent": two}, "text": "", "wish": "x",
        "folder": true});
    for ask in [&help, &look] {
        let (_, refused) = phone.post("/api/asks/context", &ask.to_string()).await;
        assert!(refused.contains("start.pin_needed"), "{refused}");
    }
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    human(&b, Request::AllowStart { allowed: true })
        .await
        .unwrap();
    let (_, refused) = phone.post("/api/asks/context", &help.to_string()).await;
    assert!(refused.contains("control.locked"), "{refused}");
    let pin = json!({ "pin": PIN }).to_string();
    let (code, answer) = phone.post("/api/unlock", &pin).await;
    assert!(matches!(code, 200 | 204), "{answer}");
    let help = ask(&phone, help).await;
    assert_eq!(
        (&help["text"], &help["machine"]),
        (&json!("Test it."), &json!("beta"))
    );
}
