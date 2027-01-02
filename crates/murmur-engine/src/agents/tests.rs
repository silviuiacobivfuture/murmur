use super::*;

#[test]
fn names_come_from_folders_and_never_clash() {
    let mut agents = Agents::default();
    let mut enable = |session: &str, folder: &str| {
        let folder = Path::new(folder);
        agents
            .enable(session, None, None, folder, false, 0)
            .unwrap();
        agents.session(session).unwrap().name.to_string()
    };
    assert_eq!(enable("1", "/src/My App"), "my-app");
    assert_eq!(enable("2", "/other/my_app"), "my-app-2");
    assert_eq!(enable("3", "/"), "agent");
    assert_eq!(enable("4", "/日本"), "agent-2");
    assert_eq!(enable("1", "/src/My App"), "my-app");
    assert_eq!(enable("5", "/src/lead"), "agent-3");
    assert_eq!(enable("6", "/Orchestrator"), "agent-4");
    assert_eq!(enable("7", "/leader"), "leader");
}

#[test]
fn activity_is_one_short_printable_line() {
    let mut agents = Agents::default();
    agents
        .enable("1", None, None, Path::new("/x"), false, 0)
        .unwrap();
    let agent = agents.session("1").unwrap();
    agent.set_activity(&format!("\n  \u{1b}[31mFixing {}\nmore", "é".repeat(500)));
    assert!(agent.activity.starts_with("[31mFixing"));
    assert_eq!(agent.activity.chars().count(), ACTIVITY_CHARS);
}
