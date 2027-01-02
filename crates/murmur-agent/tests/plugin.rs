#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{cell::RefCell, fs, path::Path};

use murmur_agent::{
    AgentError, Claude, HookEvent, WAIT_LIMIT, install_plugin, uninstall_plugin, write_plugin,
};
use serde_json::Value;

const MURMUR: &str = "/Users/ann/.local/bin/murmur";

/// Records commands instead of running them.
#[derive(Default)]
struct Recorder {
    commands: RefCell<Vec<String>>,
    fails_at: Option<&'static str>,
}

impl Claude for Recorder {
    fn run(&self, arguments: &[&str]) -> Result<String, AgentError> {
        let command = arguments.join(" ");
        self.commands.borrow_mut().push(command.clone());
        match self.fails_at {
            Some(at) if command.contains(at) => Err(AgentError::ClaudeFailed {
                command: format!("claude {command}"),
                detail: "no network".into(),
            }),
            _ => Ok(String::new()),
        }
    }
}

fn json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn installing_writes_the_plugin_and_can_be_repeated() {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("my data/plugin");
    let claude = Recorder::default();
    install_plugin(&claude, &target, Path::new(MURMUR)).unwrap();
    install_plugin(&claude, &target, Path::new(MURMUR)).unwrap();
    let expected = [
        format!("plugin marketplace add {}", target.display()),
        "plugin marketplace update murmur".into(),
        "plugin install murmur@murmur".into(),
        "plugin update murmur@murmur".into(),
    ];
    assert_eq!(claude.commands.borrow()[..4], expected);
    uninstall_plugin(&claude).unwrap();
    assert_eq!(claude.commands.borrow().len(), 10);
}

#[test]
fn a_failing_command_stops_the_installation() {
    let folder = tempfile::tempdir().unwrap();
    let claude = Recorder {
        fails_at: Some("marketplace update"),
        ..Recorder::default()
    };
    let error = install_plugin(&claude, folder.path(), Path::new(MURMUR)).unwrap_err();
    assert_eq!(claude.commands.borrow().len(), 2);
    let shown = error.failure().to_string();
    assert!(shown.contains("`claude plugin marketplace update murmur` failed"));
    assert!(shown.contains("why: no network"));
    let blocked = folder.path().join("file");
    fs::write(&blocked, "").unwrap();
    let error = write_plugin(&blocked, Path::new(MURMUR)).unwrap_err();
    assert_eq!(error.failure().code, "plugin.files");
}

#[test]
fn the_written_plugin_is_complete_and_matches_the_code() {
    let folder = tempfile::tempdir().unwrap();
    write_plugin(folder.path(), Path::new(MURMUR)).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugin");
    let count = |root: &Path| {
        let mut folders = vec![root.to_owned()];
        let mut files = 0;
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    files += 1;
                }
            }
        }
        files
    };
    assert_eq!(
        count(folder.path()),
        count(&source),
        "a file is not embedded"
    );

    let plugin = json(&folder.path().join("murmur/.claude-plugin/plugin.json"));
    assert_eq!(plugin["version"], env!("CARGO_PKG_VERSION"));
    let server = json(&folder.path().join("murmur/.mcp.json"));
    assert_eq!(server["mcpServers"]["murmur"]["command"], MURMUR);
    let skill = fs::read_to_string(folder.path().join("murmur/skills/murmur/SKILL.md")).unwrap();
    assert_eq!(skill.matches(&format!("{MURMUR} skill")).count(), 2);
    let hooks = json(&folder.path().join("murmur/hooks/hooks.json"));
    let module = hooks["modules"][0].as_str().unwrap();
    let module = fs::read_to_string(folder.path().join("murmur/hooks").join(module)).unwrap();
    assert!(module.contains(&format!("const MURMUR = \"{MURMUR}\"\n")));
    for (event, groups) in hooks["hooks"].as_object().unwrap() {
        let groups = groups.as_array().unwrap();
        let count = if event == "PostToolUse" { 2 } else { 1 };
        assert_eq!(groups.len(), count, "{event}");
        let hooks = groups.iter().flat_map(|group| {
            let hooks = group["hooks"].as_array().unwrap().iter();
            hooks.map(move |hook| (group, hook))
        });
        for (group, hook) in hooks {
            assert_eq!(hook["command"], MURMUR);
            let name = hook["args"][1].as_str().unwrap();
            assert!(name.parse::<HookEvent>().is_ok(), "{event}: {name}");
            // Only this tool, or a process would start for every other one.
            if matches!(name, "question" | "answered") {
                assert_eq!(group["matcher"], "AskUserQuestion");
            }
            // It can bring something to a subagent only if Claude waits for it.
            if name == "tool-used" {
                assert_eq!(
                    (&group["matcher"], &hook["async"]),
                    (&Value::Null, &Value::Null)
                );
            }
            if name == "question" {
                assert_eq!(event, "PermissionRequest");
                assert!(hook["timeout"].as_u64().unwrap() > WAIT_LIMIT.as_secs());
            }
            if name == "answered" {
                // Claude does not wait for it.
                assert_eq!(
                    (event.as_str(), &hook["async"]),
                    ("PostToolUse", &true.into())
                );
            }
            // Only Claudes that murmur starts have these, by their settings.
            assert!(!matches!(name, "permission" | "handover"), "{event}");
            if hook["asyncRewake"] == true {
                assert_eq!(name, "wait");
                assert!(hook["timeout"].as_u64().unwrap() > WAIT_LIMIT.as_secs());
            }
        }
    }
}

/// Claude Code offers every skill that it finds.
#[test]
fn skills_of_an_older_version_go() {
    let folder = tempfile::tempdir().unwrap();
    let skills = folder.path().join("murmur/skills");
    fs::create_dir_all(skills.join("tasks")).unwrap();
    fs::write(skills.join("tasks/SKILL.md"), "old").unwrap();
    write_plugin(folder.path(), Path::new(MURMUR)).unwrap();
    let mut left: Vec<_> = fs::read_dir(&skills)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["asdlc", "messaging", "murmur"]);
}

/// Words of versions before 0.5 would send agents looking for what is gone.
#[test]
fn agents_read_no_old_words() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut folders = vec![
        root.join("src"),
        root.join("../../plugin"),
        root.join("../../docs/templates"),
    ];
    let mut read = 0;
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            read += 1;
            let text = fs::read_to_string(&path).unwrap();
            for (number, line) in text.lines().enumerate() {
                // Frozen formats, which this crate reads and never writes.
                let is_format = ["Event::TeamSet", "team: None"]
                    .iter()
                    .any(|name| line.contains(name));
                let words = line.split(|c: char| !c.is_ascii_alphabetic());
                let is_old = words.map(str::to_lowercase).any(|word| {
                    matches!(
                        word.as_str(),
                        "team" | "teams" | "orchestrator" | "orchestrate"
                    )
                });
                let place = format!("{}:{}: {line}", path.display(), number + 1);
                assert!(!is_old || is_format, "{place}");
            }
        }
    }
    assert!(read > 40, "{read} files");
}

#[test]
fn unusual_paths_do_not_break_the_plugin() {
    let folder = tempfile::tempdir().unwrap();
    let odd = r#"C:\Users\Ann "A" B\murmur.exe"#;
    write_plugin(folder.path(), Path::new(odd)).unwrap();
    let server = json(&folder.path().join("murmur/.mcp.json"));
    assert_eq!(server["mcpServers"]["murmur"]["command"], odd);
    let skill = fs::read_to_string(folder.path().join("murmur/skills/murmur/SKILL.md")).unwrap();
    assert!(skill.contains("!`murmur skill`"));
}

/// The skill says who may do what, and the engine goes by this table.
#[test]
fn the_skill_says_what_the_engine_allows() {
    use murmur_proto::{
        TaskAct,
        TaskPart::{self, Lead, Reviewer, Worker},
        TaskState::{self, Cancelled, Done, InWork, Later, Review, ToDo},
    };
    type Act = TaskAct<(), ()>;
    let text = String::new;
    let finish = Act::Finish {
        task: (),
        result: text(),
        checked: text(),
    };
    let wait = || Act::Wait {
        task: (),
        what: text(),
    };
    let stop = || Act::Stop {
        task: (),
        why: text(),
    };
    let give = || Act::Give {
        task: (),
        to: (),
        note: text(),
    };
    let back = Act::GiveBack {
        task: (),
        missing: text(),
    };
    let to = |to: TaskState| Act::Move {
        task: (),
        to,
        why: text(),
    };
    let review = || Act::Review { task: (), by: () };
    let table: [(Act, TaskPart, TaskState, Option<TaskState>); 17] = [
        (give(), Lead, ToDo, Some(ToDo)),
        // It has to be taken back first.
        (give(), Lead, InWork, None),
        (stop(), Lead, InWork, Some(ToDo)),
        (review(), Lead, ToDo, None),
        (review(), Lead, InWork, Some(InWork)),
        (review(), Lead, Review, Some(Review)),
        (to(Later), Lead, ToDo, Some(Later)),
        (to(ToDo), Lead, Later, Some(ToDo)),
        (to(ToDo), Lead, Done, Some(ToDo)),
        (to(ToDo), Lead, Cancelled, Some(ToDo)),
        (wait(), Worker, InWork, Some(InWork)),
        (wait(), Reviewer, Review, Some(Review)),
        (finish, Worker, InWork, Some(Review)),
        (stop(), Worker, InWork, Some(ToDo)),
        (back, Reviewer, Review, Some(InWork)),
        (Act::Accept { task: () }, Reviewer, Review, Some(Done)),
        (Act::Accept { task: () }, Worker, Review, None),
    ];
    for (act, part, from, expected) in table {
        let allowed = act.allowed(from).filter(|(who, _)| who.contains(&part));
        let to = allowed.map(|(_, to)| to);
        assert_eq!(to, expected, "{act:?} by {part:?} from {from:?}");
    }
}

#[test]
fn the_templates_of_murmur_can_be_read() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/templates");
    for name in ["build", "find-out", "keep-running"] {
        let json = fs::read_to_string(folder.join(format!("{name}.json"))).unwrap();
        let template = murmur_proto::Template::read(&json).unwrap();
        assert_eq!(template.name.as_str(), name);
    }
}
