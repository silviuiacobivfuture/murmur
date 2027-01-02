#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{World, healthy, ran};
use murmur_cli::{
    Manager,
    afar::{at_login, set_at_login},
    launch_agent, logon_task, systemd_unit,
};

#[test]
fn systemd_units_restart_with_backoff_and_escape_the_path() {
    let expected = r#"[Unit]
Description=murmur: messages, files and clipboard between your machines
StartLimitIntervalSec=0

[Service]
ExecStart="/opt/50%% \"a\\b\"/murmur" daemon
Restart=on-failure
RestartSec=1
RestartSteps=6
RestartMaxDelaySec=60
# Otherwise the C library keeps freed memory apart for each thread.
Environment=MALLOC_ARENA_MAX=1

[Install]
WantedBy=default.target
"#;
    assert_eq!(systemd_unit(r#"/opt/50% "a\b"/murmur"#), expected);
}

/// Each of them was written by a version of murmur, and only the path differs.
#[tokio::test]
async fn a_file_that_the_human_changed_stays() {
    for manager in [Manager::Systemd, Manager::Launchd] {
        let mut world = World::new();
        world.env.service.manager = manager;
        world.system(|line| match line {
            "id -u" => ran(true, "501\n"),
            other => healthy(other),
        });
        let (name, moved) = match manager {
            Manager::Systemd => ("murmur.service", systemd_unit("/old place/murmur")),
            _ => (
                "murmur.daemon.plist",
                launch_agent("/old&place/murmur", "/old/log"),
            ),
        };
        let file = world.env.service.folder.join(name);
        std::fs::create_dir_all(&world.env.service.folder).unwrap();
        std::fs::write(&file, &moved).unwrap();
        assert_eq!(world.alone(&["service", "restart"]).await, 0);
        let own = std::fs::read_to_string(&file).unwrap();
        assert!(
            own.contains("/opt/murmur") && !own.contains("/old"),
            "{own}"
        );

        let changed = match manager {
            Manager::Systemd => own.replace("RestartSec=1\n", "RestartSec=9\nNice=5\n"),
            _ => own.replace("<integer>10<", "<integer>99<"),
        };
        assert_ne!(changed, own);
        std::fs::write(&file, &changed).unwrap();
        for action in ["restart", "start", "enable"] {
            assert_eq!(world.alone(&["service", action]).await, 0);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), changed, "{action}");
        }
        assert_eq!(world.alone(&["service"]).await, 0);
        let said = world.out.text();
        assert!(said.contains("You changed the service file"), "{said}");
    }
}

/// What was pasted last is kept by a program, and systemd would end it with the service.
#[tokio::test]
async fn the_clipboard_leaves_the_service_before_a_restart() {
    let mut world = World::new();
    world.holders = vec![71, 72];
    world.system(healthy);
    assert_eq!(world.alone(&["service", "restart"]).await, 0);
    let commands = world.commands.lock().unwrap();
    let call = &commands[0];
    assert!(
        call.starts_with("busctl --user call org.freedesktop.systemd1")
            && call.ends_with("fail 1 PIDs au 2 71 72 0"),
        "{commands:?}"
    );
    assert!(commands.last().unwrap().ends_with("restart murmur.service"));
}

#[test]
fn xml_files_have_the_path_escaped() {
    let agent = launch_agent("/Users/a&b/murmur", "/log<1>");
    assert!(agent.contains("<string>/Users/a&amp;b/murmur</string>\n    <string>daemon</string>"));
    assert!(agent.contains("<string>/log&lt;1&gt;</string>"));
    assert!(agent.contains("<key>SuccessfulExit</key>\n    <false/>"));
    let task = logon_task(r"C:\a&b\murmur.exe", r"PC\ana", false);
    assert!(task.contains(r"<Command>C:\a&amp;b\murmur.exe</Command>"));
    assert!(task.contains(r"<UserId>PC\ana</UserId>"));
    assert!(task.contains("<LogonTrigger>\n      <Enabled>false</Enabled>"));
    assert!(task.contains("<RestartOnFailure>") && task.contains("<ExecutionTimeLimit>PT0S<"));
}

#[tokio::test]
async fn systemd_commands_are_for_the_user_only() {
    let mut world = World::new();
    assert_eq!(world.alone(&["service", "enable"]).await, 0);
    let unit = world.env.service.folder.join("murmur.service");
    let text = std::fs::read_to_string(unit).unwrap();
    assert_eq!(text, systemd_unit("/opt/murmur"));
    for action in ["disable", "start", "stop", "restart"] {
        assert_eq!(world.alone(&["service", action]).await, 0);
    }
    assert_eq!(
        *world.commands.lock().unwrap(),
        [
            "systemctl --user daemon-reload",
            "systemctl --user enable --now murmur.service",
            "systemctl --user disable murmur.service",
            "systemctl --user daemon-reload",
            "systemctl --user start murmur.service",
            "systemctl --user stop murmur.service",
            "systemctl --user daemon-reload",
            "systemctl --user restart murmur.service",
        ]
    );
}

/// The daemon asks for it from a screen, so it must not be ended or started twice.
#[test]
fn at_login_from_a_screen_starts_and_ends_nothing() {
    for (manager, missing) in [
        (Manager::Systemd, "systemctl"),
        (Manager::Launchd, "launchctl"),
        (Manager::TaskScheduler, "schtasks"),
    ] {
        let mut world = World::new();
        world.env.service.manager = manager;
        world.system(|line| match line {
            "id -u" => ran(true, "501\n"),
            other => healthy(other),
        });
        set_at_login(&mut world.env, true).unwrap();
        set_at_login(&mut world.env, false).unwrap();
        for line in world.commands.lock().unwrap().iter() {
            let ends = [
                "--now",
                "start",
                "stop",
                "bootout",
                "bootstrap",
                "kick",
                "/Run",
                "/End",
            ];
            assert!(!ends.iter().any(|word| line.contains(word)), "{line}");
        }
        world.system(move |line| match line {
            "id -u" => ran(true, "501\n"),
            _ => Err(std::io::ErrorKind::NotFound.into()),
        });
        let now = at_login(&mut world.env);
        let problem = now.problem.unwrap();
        assert!(!now.enabled);
        assert_eq!(problem.code, "service.unsupported");
        assert!(problem.why.contains(missing), "{problem:?}");
    }
}

#[tokio::test]
async fn status_and_failures_are_reported() {
    let mut world = World::new();
    assert_eq!(world.alone(&["service"]).await, 0);
    assert!(
        world
            .out
            .text()
            .contains("Running         ✓ yes  active (running)")
    );

    world.system(|_| ran(false, ""));
    assert_eq!(world.alone(&["service", "enable"]).await, 1);
    assert!(world.err.text().contains("service.failed") && world.err.text().contains("it broke"));

    world.system(|_| Err(std::io::ErrorKind::NotFound.into()));
    assert_eq!(world.alone(&["service", "start"]).await, 1);
    assert!(world.err.text().contains("service.unsupported"));
}

#[tokio::test]
async fn launchd_loads_from_the_login_folder_only_when_enabled() {
    let mut world = World::new();
    world.env.service.manager = Manager::Launchd;
    world.system(|line| match line {
        "id -u" => ran(true, "501\n"),
        l if l.starts_with("launchctl print") => ran(false, ""),
        other => healthy(other),
    });
    let login = world.env.service.folder.join("murmur.daemon.plist");
    let manual = world.env.service.data.join("murmur.daemon.plist");
    assert_eq!(world.alone(&["service", "enable"]).await, 0);
    assert!(login.exists());
    assert_eq!(world.alone(&["service", "disable"]).await, 0);
    assert!(!login.exists());
    assert_eq!(world.alone(&["service", "start"]).await, 0);
    assert!(manual.exists() && !login.exists());
    let commands = world.commands.lock().unwrap().join("\n");
    let load = |path: &std::path::Path| format!("launchctl bootstrap gui/501 {}", path.display());
    assert!(commands.contains(&load(&login)) && commands.contains(&load(&manual)));
}

#[tokio::test]
async fn windows_tasks_are_per_user_and_utf16() {
    let mut world = World::new();
    world.env.service.manager = Manager::TaskScheduler;
    world.system(|line| ran(!line.contains("/Query"), ""));
    assert_eq!(
        world.alone(&["service", "enable"]).await,
        0,
        "{}",
        world.err.text()
    );
    let path = world.env.service.data.join("task.xml");
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes[..2], [0xff, 0xfe]);
    let units: Vec<_> = bytes[2..]
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let text = String::from_utf16(&units).unwrap().replace("\r\n", "\n");
    assert_eq!(text, logon_task("/opt/murmur", r"PC\ana", true));
    let commands = world.commands.lock().unwrap();
    let create = format!("schtasks /Create /F /TN murmur-ana /XML {}", path.display());
    assert!(commands.contains(&create), "{commands:?}");
    assert_eq!(commands.last().unwrap(), "schtasks /Run /TN murmur-ana");
}
