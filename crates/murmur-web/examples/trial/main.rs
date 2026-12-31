//! Tries on a real phone whether murmur's page can be an app with push: with a
//! certificate that this program makes, on a bare address. It is no part of
//! murmur, and does not touch the murmur that is installed.
//!
//! ```text
//! trial <address> <folder> [name]    serves the trial
//! trial send <folder>                sends a notification, also if nothing serves
//! ```

mod answer;
mod certificates;
mod push;
mod record;
mod send;
mod site;
#[cfg(test)]
mod tests;

use std::{
    error::Error,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use record::Record;
use site::Site;
use tokio::sync::mpsc;

/// Not those of murmur.
pub const PORT: u16 = 47811;
/// Long enough to lock the phone first.
const TIME_TO_LOCK: Duration = Duration::from_secs(20);
const USAGE: &str = "usage: trial <address> <folder> [name]\n       trial send <folder>";
const COMMANDS: &str = "Press Enter to send a notification. Other commands:
  off      act as if this machine is off
  on       serve again
  results  show what each phone reported
  quit     end the trial";

type Fallible<T> = Result<T, Box<dyn Error + Send + Sync>>;

fn main() -> Fallible<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["send", folder] => {
            let record = Record::open(Path::new(folder))?;
            send::to_all(&record);
            Ok(())
        }
        [address, folder] => serve(address, folder, None),
        [address, folder, name] => serve(address, folder, Some(name)),
        _ => Err(USAGE.into()),
    }
}

fn serve(address: &str, folder: &str, name: Option<&str>) -> Fallible<()> {
    let address: IpAddr = address.parse()?;
    if address.is_unspecified() || address.is_multicast() {
        return Err("give the one address of this machine that the phone can reach".into());
    }
    let folder = PathBuf::from(folder);
    let record = Arc::new(Record::create(&folder, address, name)?);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let ended = runtime.block_on(run(address, record));
    // The thread that reads the terminal cannot be woken.
    runtime.shutdown_background();
    ended
}

async fn run(address: IpAddr, record: Arc<Record>) -> Fallible<()> {
    let (subscribed, mut news) = mpsc::unbounded_channel();
    let site = Site::start(address, PORT, record.clone(), subscribed).await?;
    println!("Open this on the phone: {}\n", site.start_url());
    println!("Fingerprint of the certificate (SHA-256):");
    println!("{}\n\n{COMMANDS}\n", record.trial.fingerprint()?);

    let mut typed = typed();
    loop {
        tokio::select! {
            Some(()) = news.recv() => {
                println!("A phone turned on notifications. The first one goes out in 20 seconds.");
                let record = record.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(TIME_TO_LOCK).await;
                    send_now(record).await;
                });
            }
            Some(line) = typed.recv() => match line.trim() {
                "" => send_now(record.clone()).await,
                "off" => { site.set_off(true); println!("Off. No phone can reach the trial."); }
                "on" => { site.set_off(false); println!("On."); }
                "results" => println!("{}", record.results()),
                "quit" => return Ok(()),
                _ => println!("{COMMANDS}"),
            },
            // Without a terminal it serves until it is stopped.
            else => std::future::pending().await,
        }
    }
}

async fn send_now(record: Arc<Record>) {
    if let Err(error) = tokio::task::spawn_blocking(move || send::to_all(&record)).await {
        println!("Sending stopped: {error}");
    }
}

fn typed() -> mpsc::UnboundedReceiver<String> {
    let (give, take) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            let Ok(line) = line else { return };
            if give.send(line).is_err() {
                return;
            }
        }
    });
    take
}
