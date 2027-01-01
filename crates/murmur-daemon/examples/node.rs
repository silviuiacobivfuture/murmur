//! Runs a daemon on the real tailnet with its data in a given folder.
//! Usage: node <folder>. Stops on Ctrl+C or when its input closes.

use std::path::PathBuf;

use murmur_daemon::{Config, Network, PORT, run};
use tokio::io::AsyncReadExt;

#[tokio::main]
async fn main() {
    let Some(folder) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: node <folder>");
        std::process::exit(2);
    };
    let config = Config {
        find_place: Some(std::sync::Arc::new(|_| {
            murmur_client::place::Place::Terminal("tests".into())
        })),
        socket: folder.join("daemon.sock"),
        folder: folder.join("data"),
        network: Network::tailnet(PORT),
        updater: None,
        starter: None,
        terminal: None,
        find_claude: None,
        find_tools: None,
        timing: murmur_daemon::Timing::default(),
        version: murmur_daemon::VERSION.into(),
        news: None,
        program: None,
        speaker: None,
    };
    let input_closed = async {
        let mut byte = [0];
        while matches!(tokio::io::stdin().read(&mut byte).await, Ok(1)) {}
    };
    if let Err(error) = run(config, input_closed).await {
        eprintln!("{}", murmur_core::render(&error));
        std::process::exit(1);
    }
}
