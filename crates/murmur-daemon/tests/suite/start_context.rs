//! What a lead that murmur starts has in its system prompt.

use murmur_proto::*;

use super::{
    contexts::{agent, read, set, until_text},
    start_agent::{Desktop, api, begin, named, new, runs, take, until},
};
use crate::common::claude::*;

/// What is in the file that the arguments name, and nobody else can read.
fn in_file(arguments: &str) -> String {
    use std::os::unix::fs::PermissionsExt;

    let (_, file) = arguments
        .split_once("--append-system-prompt-file ")
        .unwrap();
    let file = file.split(' ').next().unwrap();
    let mode = std::fs::metadata(file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    std::fs::read_to_string(file).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_lead_gets_the_texts_in_a_file_that_only_the_human_can_read() {
    let (a, b, claude) = leaderless().await;
    let write = async |of, text: &str| human(&a, set(of, text, None)).await.unwrap();
    write(ContextOf::Global, "speak Romanian").await;
    write(ContextOf::Room, "sell shoes").await;
    until_text(&b, ContextOf::Room, "sell shoes").await;
    until_text(&b, ContextOf::Global, "speak Romanian").await;
    human(&a, start_on("beta", None)).await.unwrap();
    let key = claude.key().await;
    let call = &claude.calls("--bg")[0].clone();
    assert!(!call.contains("shoes") && !call.contains("Romanian"));
    let text = in_file(call);
    assert!(text.contains("| speak Romanian") && text.contains("| sell shoes"));

    claude.is_running(true);
    report(&b, NEW, &key).await;
    // Its hook knows from these what it has already.
    let env = claude.read("env");
    let marks = env
        .lines()
        .find_map(|line| line.strip_prefix("MURMUR_CONTEXT="));
    let name = b.status().await.lead.unwrap();
    human(&a, set(agent(&name.to_string()), "lead well", None))
        .await
        .unwrap();
    until_text(&b, agent(&name.to_string()), "lead well").await;
    let parts = read(&b, &name.to_string()).await.parts;
    let has = |part: &ContextPart| {
        marks
            .unwrap()
            .split(';')
            .any(|one| one == part.named_mark())
    };
    assert_eq!(
        parts.iter().map(has).collect::<Vec<_>>(),
        [true, true, false]
    );
}

/// In the background, in a window, and again in its conversation: all as a lead.
#[tokio::test(flavor = "multi_thread")]
async fn every_agent_that_the_human_starts_gets_the_texts_too() {
    let (a, b, claude) = leaderless().await;
    human(&a, set(ContextOf::Global, "speak Romanian", None))
        .await
        .unwrap();
    until_text(&b, ContextOf::Global, "speak Romanian").await;
    let marks = |known: &str| assert!(known.starts_with("global="), "{known}");

    let id = begin(&a, new(named("web"))).await;
    claude.key().await;
    let arguments = &claude.calls("--bg")[0].clone();
    assert!(in_file(arguments).contains("| speak Romanian"));
    let env = claude.read("env");
    let known = env
        .lines()
        .find_map(|line| line.strip_prefix("MURMUR_CONTEXT="));
    marks(known.unwrap());
    until(&a, &id, |one| one.step == StartStep::Running).await;

    let mut desktop = Desktop::new(&b, Some("kitty")).await;
    let id = begin(&a, new(named("api"))).await;
    desktop.opens(&b, false, None).await;
    let run = take(&b, &id).await;
    let line = run.arguments.join(" ");
    assert!(!line.contains("Romanian") && in_file(&line).contains("| speak Romanian"));
    marks(&run.marks);
    let first = run.marks.clone();
    runs(&b, &id).await;
    report(&b, "another-session-id", &run.key.0).await;
    until(&a, &id, |one| one.step == StartStep::Joined).await;

    // Its own text comes from its hook, since the file is for all agents.
    let own = agent(&api().to_string());
    human(&a, set(own.clone(), "only for api", None))
        .await
        .unwrap();
    until_text(&b, own, "only for api").await;
    human(&a, set(ContextOf::Global, "speak German", None))
        .await
        .unwrap();
    until_text(&b, ContextOf::Global, "speak German").await;
    b.ask(offline("another-session-id")).await.unwrap();
    a.until("offline", |s| {
        status_of(s, "api") == Some(AgentStatus::Offline)
    })
    .await;
    let again = Request::Start(StartAsk::Again {
        agent: api(),
        window: Some(true),
    });
    let id = begin(&a, again).await;
    desktop.opens(&b, false, None).await;
    let run = take(&b, &id).await;
    // It keeps its first system prompt, so its hook has to know what is in that one.
    assert_eq!(run.marks, first);
    assert!(
        !run.arguments
            .contains(&"--append-system-prompt-file".into())
    );
}
