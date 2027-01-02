//! Random lives of a household: changes, backups, machines that break or are lost, and
//! restores. The seed is printed, so that a failure can be tried again:
//! `MURMUR_BACKUP_SEED=7 cargo test -p murmur-daemon --test suite backup_random`.
//! `MURMUR_BACKUP_RUNS` says how many lives there are.

use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use murmur_proto::Status;

use crate::common::{backups::*, *};

/// A small generator (xorshift), since nothing here has to be secret.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % most as u64) as usize
    }
}

fn number(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn backup_random_lives() {
    let clock = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let fixed = number("MURMUR_BACKUP_SEED");
    let runs = match fixed {
        Some(_) => 1,
        None => number("MURMUR_BACKUP_RUNS").unwrap_or(1),
    };
    for run in 0..runs {
        let seed = fixed.unwrap_or(clock.as_nanos() as u64 + run).max(1);
        println!("MURMUR_BACKUP_SEED={seed}");
        Box::pin(life(Dice(seed))).await;
    }
}

/// The last backup, and what was there when it was made.
struct Saved {
    file: PathBuf,
    kept: Kept,
}

async fn life(mut dice: Dice) {
    let count = 1 + dice.below(3);
    let mut all = household(count).await;
    let mut at = 0;
    let mut saved = save(&all[0], at).await;
    for step in 2..6 + dice.below(6) as u32 {
        match dice.below(3) {
            0 => writes(&all[0], "api@alpha", step).await,
            1 => wants(&all[0], &format!("Purpose {step}")).await,
            _ => {
                at += 1;
                saved = save(&all[0], at).await;
            }
        }
    }
    let now = kept(&all[0]).await;
    let is_even = |status: &Status| status.settings.purpose.text == now.purpose;
    for machine in &all {
        machine.until("the newest purpose", is_even).await;
    }
    let is_all = count == 1 || dice.below(2) == 0;
    println!("{count} machines, all lost: {is_all}");
    let gone = if is_all { count } else { 1 };
    for machine in &mut all[..gone] {
        machine.stop().await;
    }
    let new = Machine::start(&all[0].addresses).await;
    let (how, wanted) = match is_all {
        true => (alone(&[]), saved.kept.clone()),
        false => (through(found(&new).await, PASSWORD), now),
    };
    new.bring_back(&saved.file, "desk", how).await.unwrap();
    new.until_back(&wanted).await;
    let back = kept(&new).await;
    assert_eq!(back.purpose, wanted.purpose);
    assert_eq!(back.rules, wanted.rules);
    assert_eq!(back.rooms, wanted.rooms);
    if is_all {
        assert_eq!(back, wanted);
    }
    // The first machine wakes up again. It must not get into a room that came back alone.
    all[0].resume().await;
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    if is_all {
        assert_eq!(names(&new.status().await).len(), 1);
    }
}

async fn save(machine: &Machine, number: u32) -> Saved {
    let kept = kept(machine).await;
    let made = machine.save(&format!("random-{number}"), false).await;
    Saved {
        file: made.file,
        kept,
    }
}
