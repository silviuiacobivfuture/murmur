//! `murmur daemon`.

use std::time::Duration;

use clap::{Arg, ArgMatches, Command};
use murmur_cli::exit;
use murmur_daemon::{Config, Network, PORT};

use crate::{Outcome, companion, failure, spread, start_again};

const RESTART: Duration = Duration::from_secs(5);
/// Another one runs in this desktop session, started by i3 for example.
const RECHECK: Duration = Duration::from_secs(60);

pub fn command() -> Command {
    Command::new("daemon")
        .about("Run the background service in this terminal")
        .arg(
            Arg::new("port")
                .long("port")
                .value_parser(clap::value_parser!(u16).range(1024..))
                .help("UDP port, the same on every machine [default: 47800]"),
        )
}

pub async fn run(matches: ArgMatches) -> Outcome {
    let port = matches.get_one("port").copied().unwrap_or(PORT);
    let config = Config {
        folder: murmur_cli::data_folder(),
        socket: murmur_client::default_path(),
        network: Network::tailnet(port),
        updater: Some(std::sync::Arc::new(spread::start)),
    };
    let desktop = tokio::spawn(keep_companion());
    let result = murmur_daemon::run(config, stopped()).await;
    desktop.abort();
    result.map(|()| exit::OK).map_err(|error| failure(&error))
}

async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Runs the desktop part beside the daemon where there is a desktop.
async fn keep_companion() {
    let graphical = cfg!(any(target_os = "macos", windows))
        || std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty());
    if !graphical {
        return;
    }
    loop {
        let Ok(process) = start_again("desktop") else {
            return;
        };
        let ended = tokio::process::Command::from(process)
            .kill_on_drop(true)
            .status()
            .await;
        let busy = ended.is_ok_and(|status| status.code() == Some(companion::ALREADY.into()));
        tokio::time::sleep(if busy { RECHECK } else { RESTART }).await;
    }
}
