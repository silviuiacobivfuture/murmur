//! What a lead that murmur starts has in its system prompt.

use murmur_proto::*;

use super::contexts::{agent, read, set, until_text};
use crate::common::claude::*;

#[tokio::test(flavor = "multi_thread")]
async fn a_new_lead_gets_the_texts_in_a_file_that_only_the_human_can_read() {
    use std::os::unix::fs::PermissionsExt;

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
    let (_, file) = call.split_once("--append-system-prompt-file ").unwrap();
    let file = file.split(' ').next().unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains("| speak Romanian") && text.contains("| sell shoes"));
    let mode = std::fs::metadata(file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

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
