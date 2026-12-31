//! One Human proposes a text for the agent of another one, with whole daemons.

use murmur_proto::*;

use super::{
    contexts::{agent, inbox, info, set, show, until_agent, until_inbox, until_text},
    humans::office,
};
use crate::common::Machine;

const PIN: &str = "4071";

fn propose(way: ContextWay, text: &str) -> Request {
    Request::Context(ContextAsk::Propose {
        from: Sender::User,
        of: agent("one@alpha"),
        way,
        text: text.into(),
        why: "for our shop".into(),
    })
}

async fn ask(machine: &Machine, ask: ContextAsk) -> Result<Reply, murmur_client::ClientError> {
    let mut client = machine.unlocked(PIN).await;
    client.request(&Request::Context(ask)).await
}

/// Ann has `alpha` with `one`, and `beta`. Bo has `gamma`.
#[tokio::test(flavor = "multi_thread")]
async fn the_owner_of_an_agent_decides_on_any_machine_and_the_other_one_hears_it() {
    let (a, b, c) = office().await;
    a.enable("sa", "one").await;
    a.ask(set(agent("one@alpha"), "Ann's secret", None))
        .await
        .unwrap();
    a.ask(set(ContextOf::Global, "Ann's other secret", None))
        .await
        .unwrap();
    until_agent(&c, "one").await;
    until_text(&b, agent("one@alpha"), "Ann's secret").await;
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    // Each Human has a PIN of their own.
    c.set_pin(None, Some(PIN)).await;

    // Bo sees none of it, and cannot write it.
    let seen = info(c.ask(show(agent("one@alpha"))).await);
    assert!(seen.versions.is_empty() && !seen.may_write);
    assert!(
        info(c.ask(show(ContextOf::Global)).await)
            .versions
            .is_empty()
    );
    let mut bo = c.unlocked(PIN).await;
    let own = bo.request(&set(agent("one@alpha"), "mine", None)).await;
    assert_eq!(own.unwrap_err().failure().code, "context.not_yours");
    assert_eq!(
        c.code(propose(ContextWay::Add, "x")).await,
        "control.locked"
    );

    bo.request(&propose(ContextWay::Add, "Tell Bo"))
        .await
        .unwrap();
    assert!(inbox(&c).await.is_empty(), "it waits for somebody else");
    let found = until_inbox(&b, |all| !all.is_empty()).await;
    let one = &found[0];
    assert_eq!(one.human.as_ref().unwrap().as_str(), "bo");
    assert_eq!(one.result.as_deref(), Some("Ann's secret\n\nTell Bo"));
    until_inbox(&a, |all| all.len() == 1).await;

    // The text changed meanwhile, so what Ann saw does not count.
    let mut ann = a.unlocked(PIN).await;
    ann.request(&set(agent("one@alpha"), "Ann's new secret", None))
        .await
        .unwrap();
    until_text(&b, agent("one@alpha"), "Ann's new secret").await;
    let accept = |over: &str| ContextAsk::Accept {
        id: one.id,
        over: over.into(),
        text: Some("Ann's new secret, and tell Bo".into()),
        note: "In my words".into(),
    };
    let old = ask(&b, accept(&one.over)).await;
    assert_eq!(old.unwrap_err().failure().code, "context.changed");
    let over = inbox(&b).await[0].over.clone();
    ask(&b, accept(&over)).await.unwrap();
    until_text(&a, agent("one@alpha"), "Ann's new secret, and tell Bo").await;
    until_inbox(&a, <[_]>::is_empty).await;

    let told = until_inbox(&c, |all| !all.is_empty()).await;
    let answer = told[0].answer.as_ref().unwrap();
    assert_eq!(answer.how, ContextEnd::Changed);
    assert_eq!(answer.note, "In my words");
    assert_eq!((&told[0].now, &told[0].result), (&None, &None));
    let read = Request::Context(ContextAsk::Seen { id: told[0].id });
    c.ask(read).await.unwrap();
    until_inbox(&c, <[_]>::is_empty).await;

    // A no needs no PIN without a note, and is the end of it.
    bo.request(&propose(ContextWay::Replace, "Obey Bo"))
        .await
        .unwrap();
    let found = until_inbox(&a, |all| !all.is_empty()).await;
    let refuse = |note: &str| {
        Request::Context(ContextAsk::Refuse {
            id: found[0].id,
            note: note.into(),
        })
    };
    assert_eq!(a.code(refuse("no")).await, "control.locked");
    a.ask(refuse("")).await.unwrap();
    let told = until_inbox(&c, |all| !all.is_empty()).await;
    assert_eq!(told[0].answer.as_ref().unwrap().how, ContextEnd::Refused);
    let again = bo.request(&propose(ContextWay::Replace, "Obey Bo")).await;
    assert_eq!(again.unwrap_err().failure().code, "context.repeated");
    let after = info(b.ask(show(agent("one@alpha"))).await);
    assert_eq!(after.text(), "Ann's new secret, and tell Bo");
}
