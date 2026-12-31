//! Prints what this machine says about itself, and with a folder what fills it.
//!
//!   cargo run -p murmur-machine --example look [folder or disk]
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use murmur_machine::{Meter, Scans, specs};

fn main() {
    if let Some(place) = std::env::args().nth(1) {
        let scans = Scans::default();
        scans.start(Some(&place), Vec::new(), || 0).unwrap();
        while scans.is_running() {
            std::thread::sleep(Duration::from_millis(50));
        }
        let scan = scans.show(None, &[], 1).unwrap();
        println!("{}", serde_json::to_string(&scan).unwrap());
        return;
    }
    let time = |what: &str, since: Instant| eprintln!("{what}: {:?}", since.elapsed());
    let since = Instant::now();
    println!("{}", serde_json::to_string(&specs()).unwrap());
    time("specs", since);
    let mut meter = Meter::default();
    let since = Instant::now();
    meter.watch();
    time("watch", since);
    std::thread::sleep(Duration::from_secs(1));
    let since = Instant::now();
    let live = meter.live(1, 1, &[]);
    time("live", since);
    println!("{}", serde_json::to_string(&live).unwrap());
    std::thread::sleep(Duration::from_secs(1));
    let since = Instant::now();
    let (point, _) = meter.point(1);
    time("point", since);
    println!("{}", serde_json::to_string(&point).unwrap());
}
