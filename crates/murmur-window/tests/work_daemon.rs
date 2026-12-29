//! An agent's work from a real daemon that reads an invented transcript.
// The stand-in for the desktop needs a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::{fs, io::Write, path::Path, sync::Arc, time::Duration};

use eframe::egui::Key;
use murmur_client::Client;
use murmur_daemon::{Config, Network, Timing, run};
use murmur_proto::{Reply, Request, Secret};
use serde_json::{Value, json};
use support::stage::Stage;
use tokio::{runtime::Runtime, sync::oneshot};

const PASSWORD: &str = "correct horse battery";

const SIZE: (f32, f32) = (1120.0, 740.0);

struct Real {
    runtime: Runtime,
    stage: Stage,
    _stop: oneshot::Sender<()>,
}

impl Real {
    fn start() -> Self {
        let stage = Stage::new(None, SIZE);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let config = Config {
            folder: stage.folder.path().join("data"),
            socket: stage.socket(),
            network: Network::Fixed(Arc::default()),
            updater: None,
            starter: None,
            timing: Timing::default(),
            version: murmur_daemon::VERSION.into(),
            news: None,
        };
        runtime.spawn(run(config, async {
            let _ = stopped.await;
        }));
        Self {
            runtime,
            stage,
            _stop: stop,
        }
    }

    fn ask(&self, request: Request) -> Reply {
        let socket = self.stage.socket();
        self.runtime.block_on(async {
            for _ in 0..1_000 {
                if let Ok(mut client) = Client::connect(&socket).await {
                    return client.request(&request).await.unwrap();
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("the daemon did not start");
        })
    }
}

fn append(path: &Path, lines: &[Value]) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}

fn line(kind: &str, content: Value) -> Value {
    json!({"type": kind, "timestamp": "2026-01-02T03:04:05.000Z",
        "message": {"role": kind, "content": content}})
}

#[test]
fn a_real_transcript_is_shown_and_followed() {
    let mut real = Real::start();
    real.ask(Request::CreateRoom {
        room: "home".parse().unwrap(),
        machine: "desk".parse().unwrap(),
        password: Secret(PASSWORD.into()),
        another: false,
    });
    real.ask(Request::EnableAgent {
        claude_session: "sa".into(),
        name: None,
        title: Some("one".into()),
        folder: "/work".into(),
        switch: false,
    });
    let folder = real.stage.folder.path().join("claude/projects/app");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("sa.jsonl");
    let call = |id: &str, command: &str| json!({"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}});
    let result =
        |id: &str, text: &str| json!([{"type": "tool_result", "tool_use_id": id, "content": text}]);
    append(
        &path,
        &[
            line("user", json!("Please list the files")),
            line("assistant", json!([call("t1", "ls")])),
            line("user", result("t1", "README.md")),
            line("assistant", json!([call("t2", "pwd")])),
            line("user", result("t2", "/work")),
            line(
                "assistant",
                json!([{"type": "text", "text": "There is one file."}]),
            ),
        ],
    );
    real.ask(Request::Transcript {
        claude_session: "sa".into(),
        path: path.clone(),
    });

    let stage = &mut real.stage;
    stage.wait_for("Connected");
    stage.open_work("one@desk");
    stage.wait_for("There is one file.");
    assert!(stage.shows("Please list the files"));
    stage.press_line("Ran 2 commands");
    stage.press_line("Ran ls");
    assert!(stage.shows("README.md") && stage.shows("command: ls"));

    // The waiting request brings what is written now.
    std::thread::sleep(Duration::from_millis(500));
    stage.settle();
    let more = |text: &str| line("assistant", json!([{"type": "text", "text": text}]));
    append(&path, &[more("And one more thing.")]);
    stage.wait_for("And one more thing.");

    // With a PIN it is gone until that is given, and then follows again.
    real.ask(Request::SetPin {
        current: None,
        new: Some(Secret("4711".into())),
        password: Some(Secret(PASSWORD.into())),
    });
    let stage = &mut real.stage;
    stage.wait_for("it needs your PIN");
    assert!(!stage.shows("one more thing"));
    stage.click("Unlock");
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for("And one more thing.");
    append(&path, &[more("The very last.")]);
    stage.wait_for("The very last.");
    stage.ctrl(Key::L);
    stage.wait_for("it needs your PIN");
    assert!(!stage.shows("The very last."));
}
