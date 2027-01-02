use super::*;

const START: u64 = 1_000_000_000;
const DAY_SECS: u64 = 24 * 60 * 60;

fn device(last: u8, own: bool) -> (IpAddr, bool) {
    ([100, 64, 0, last].into(), own)
}

/// Tries all the time for `secs`, in turn on each of the machines, and says how often.
fn guesses(machines: usize, from: impl Fn(u64) -> (IpAddr, bool), secs: u64) -> usize {
    let mut all = vec![Vec::new(); machines];
    let mut count = 0;
    for second in 0..secs {
        let now = START + second * 1000;
        let who = from(second);
        for at in 0..machines {
            let others: Vec<_> = (0..machines)
                .filter(|other| *other != at)
                .flat_map(|other| all[other].clone())
                .collect();
            if wait(&all[at], &others, who, now).is_none() {
                note_wrong(&mut all[at], who, now);
                count += 1;
            }
        }
    }
    count
}

#[test]
fn typing_errors_are_free_and_the_pause_grows() {
    let (mut tries, who) = (Vec::new(), device(1, false));
    let mut pauses = Vec::new();
    for _ in 0..16 {
        let now = START;
        let pause = wait(&tries, &[], who, now).unwrap_or(0);
        pauses.push(pause);
        note_wrong(&mut tries, who, now);
    }
    assert_eq!(pauses[..8], [0, 0, 0, 0, 2, 4, 8, 16]);
    assert_eq!(pauses.last(), Some(&LONGEST_SECS));
}

#[test]
fn an_attack_gains_nothing_on_more_machines() {
    let who = |_| device(1, false);
    let (one, five) = (guesses(1, who, DAY_SECS / 8), guesses(5, who, DAY_SECS / 8));
    assert!(one < 40 && five <= one + 5, "{one} {five}");
}

#[test]
fn an_attack_gains_little_from_more_addresses() {
    let many = |second: u64| device((second % 250) as u8, false);
    let guesses = guesses(1, many, DAY_SECS / 8);
    assert!(guesses < 40, "{guesses} guesses from 250 addresses");
}

#[test]
fn strangers_do_not_keep_out_the_devices_of_the_human() {
    let mut tries = Vec::new();
    for last in 1..200 {
        note_wrong(&mut tries, device(last, false), START);
    }
    assert!(tries.len() <= MAX_TRIES + 2);
    assert!(wait(&tries, &[], device(250, false), START).is_some());
    assert_eq!(wait(&tries, &[], device(250, true), START), None);
}

#[test]
fn a_right_one_counts_on_all_machines_and_only_for_its_address() {
    let (who, other) = (device(1, false), device(2, false));
    let (mut here, mut there) = (Vec::new(), Vec::new());
    for _ in 0..6 {
        note_wrong(&mut there, who, START);
        note_wrong(&mut there, other, START);
    }
    assert!(wait(&here, &there, who, START).is_some());
    note_right(&mut here, who, START);
    assert_eq!(wait(&here, &there, who, START), None);
    assert!(wait(&here, &there, other, START).is_some());
    // A wrong one after it counts again.
    note_wrong(&mut here, who, START);
    assert_eq!(here.last().map(|one| one.wrong), Some(1));
}

#[test]
fn a_clock_that_is_ahead_makes_no_pause_longer() {
    let who = device(1, false);
    let mut ahead = Vec::new();
    for _ in 0..30 {
        note_wrong(&mut ahead, who, START + DAY_SECS * 1000 * 300);
    }
    let pause = wait(&[], &ahead, who, START).unwrap();
    assert!(pause <= LONGEST_SECS);
    // And after a day nothing is left of it.
    let mut old = Vec::new();
    for _ in 0..30 {
        note_wrong(&mut old, who, START);
    }
    assert_eq!(wait(&[], &old, who, START + DAY_SECS * 1000), None);
}
