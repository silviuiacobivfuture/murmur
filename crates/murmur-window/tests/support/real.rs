//! A window with a whole daemon, which knows no other machine.

use std::{sync::Arc, time::Duration};

use murmur_client::Client;
use murmur_daemon::{Config, Network, Timing, run};
use murmur_proto::{FirstPin, LoginAsk, Reply, Request, Secret};
use tokio::{runtime::Runtime, sync::oneshot};

use super::stage::Stage;

pub const PASSWORD: &str = "correct horse battery";

const SIZE: (f32, f32) = (1120.0, 740.0);

pub struct Real {
    runtime: Runtime,
    pub stage: Stage,
    _stop: oneshot::Sender<()>,
}

impl Real {
    pub fn start() -> Self {
        let stage = Stage::new(None, SIZE);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let config = Config {
            find_place: Some(std::sync::Arc::new(|_| {
                murmur_client::place::Place::Terminal("tests".into())
            })),
            folder: stage.folder.path().join("data"),
            socket: stage.socket(),
            network: Network::Fixed(Arc::default()),
            updater: None,
            starter: None,
            terminal: None,
            find_claude: None,
            find_tools: None,
            timing: Timing::default(),
            version: murmur_daemon::VERSION.into(),
            news: None,
            program: None,
            speaker: None,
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

    pub fn create(&self, room: &str) {
        self.ask(Request::CreateRoom {
            room: room.parse().unwrap(),
            machine: "desk".parse().unwrap(),
            password: Some(Secret(PASSWORD.into())),
            another: true,
            pin: FirstPin::None,
        });
        // To choose the password logs nobody in.
        self.ask(Request::Login(LoginAsk::In {
            password: Secret(PASSWORD.into()),
            once: false,
        }));
    }

    pub fn enable(&self, claude: &str, title: &str) {
        self.ask(Request::EnableAgent {
            claude_session: claude.into(),
            name: None,
            title: Some(title.into()),
            folder: "/work".into(),
            switch: false,
        });
    }

    pub fn status(&self) -> murmur_proto::Status {
        match self.ask(Request::Status) {
            Reply::Status(status) => status,
            other => panic!("{other:?}"),
        }
    }

    pub fn ask(&self, request: Request) -> Reply {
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
