use murmur_proto::Failure;

use super::*;

fn file(id: u64, done: u64, total: u64) -> Transfer {
    Transfer {
        id,
        direction: Direction::Receiving,
        what: Moving::File,
        machine: "laptop".parse().unwrap(),
        name: format!("{id}.txt"),
        done,
        total,
        failed: false,
        picture: None,
        cancelled: false,
        why: None,
        set: None,
    }
}

fn of_set(id: u64, sizes: &[u64], done: u64) -> Transfer {
    let at = id as usize;
    Transfer {
        set: TransferSet::of(77, sizes, at),
        ..file(id, done, sizes[at])
    }
}

fn failed(id: u64) -> Transfer {
    Transfer {
        failed: true,
        why: Some(Box::new(Failure {
            code: "net.lost".into(),
            message: "the connection was lost".into(),
            why: "laptop went to sleep".into(),
            fix: "wake it".into(),
        })),
        ..file(id, 40, 100)
    }
}

struct Clock(Progress, Instant);

impl Clock {
    fn new() -> Self {
        Self(Progress::default(), Instant::now())
    }
    fn tell(&mut self, transfer: &Transfer) -> Option<FileId> {
        self.0.apply("home", transfer, false, self.1)
    }
    fn wait(&mut self, millis: u64) -> bool {
        self.1 += Duration::from_millis(millis);
        self.0.is_shown(self.1)
    }
}

#[test]
fn what_ends_at_once_shows_no_card() {
    let mut clock = Clock::new();
    clock.tell(&file(1, 10, 100));
    assert!(!clock.wait(600));
    clock.tell(&file(1, 100, 100));
    assert!(!clock.wait(200));
    assert!(!clock.wait(4_000));
}

#[test]
fn many_small_files_are_one_long_thing() {
    let mut clock = Clock::new();
    let sizes = [100; 12];
    for id in 0..12 {
        clock.tell(&of_set(id, &sizes, 1));
        clock.wait(100);
        clock.tell(&of_set(id, &sizes, 100));
    }
    assert!(clock.wait(10));
}

#[test]
fn a_set_shows_all_of_it_and_goes_after_a_moment() {
    let mut clock = Clock::new();
    let sizes = [1_000_000_000, 2_000_000_000, 400_000_000];
    clock.tell(&of_set(0, &sizes, 1_000_000_000));
    clock.tell(&of_set(1, &sizes, 0));
    assert!(clock.wait(1_000));
    clock.tell(&of_set(1, &sizes, 200_000_000));
    assert!(clock.wait(1_000));
    let whole = clock.0.whole(clock.1);
    assert_eq!(whole.title, "Receiving from laptop");
    assert!(
        whole.detail.starts_with("1 of 3 files, 1.2 of 3.4 GB, "),
        "{}",
        whole.detail
    );
    assert!(whole.detail.contains("/s, ") && whole.detail.ends_with(" left"));
    assert_eq!((whole.state, whole.waiting), (State::Moving, 1));

    clock.tell(&of_set(1, &sizes, 2_000_000_000));
    clock.tell(&of_set(2, &sizes, 400_000_000));
    assert!(clock.wait(2_900));
    let whole = clock.0.whole(clock.1);
    assert_eq!(whole.title, "Received from laptop");
    assert_eq!(whole.detail, "3 of 3 files, 3.4 GB");
    assert!(!clock.wait(200));
    assert!(!clock.0.is_busy());
}

#[test]
fn a_fault_shows_its_reason_at_once_and_stays_until_it_is_seen() {
    let mut clock = Clock::new();
    clock.tell(&failed(1));
    assert!(clock.wait(0));
    assert!(clock.wait(60 * 60 * 1_000));
    let State::Failed { why, fix } = clock.0.whole(clock.1).state else {
        panic!("it is a fault");
    };
    assert_eq!(why, "the connection was lost: laptop went to sleep");
    assert_eq!(fix, "wake it");
    clock.0.seen();
    assert!(!clock.wait(0));
}

#[test]
fn a_fault_that_nobody_wants_to_hear_about_opens_no_card() {
    let mut progress = Progress::default();
    let now = Instant::now();
    progress.apply("home", &failed(1), true, now);
    assert!(!progress.is_shown(now));
}

#[test]
fn what_the_human_stopped_is_no_fault_and_goes_by_itself() {
    let mut clock = Clock::new();
    clock.tell(&file(1, 10, 100));
    assert!(clock.wait(800));
    let stopped = Transfer {
        failed: true,
        cancelled: true,
        ..file(1, 20, 100)
    };
    clock.tell(&stopped);
    assert!(clock.wait(100));
    assert_eq!(clock.0.whole(clock.1).state, State::Stopped);
    assert!(!clock.wait(3_000));
}

#[test]
fn stop_counts_for_the_files_that_wait_but_not_for_a_later_paste() {
    let mut clock = Clock::new();
    let sizes = [100, 100, 100];
    assert_eq!(clock.tell(&of_set(0, &sizes, 10)), None);
    let stopped = clock.0.stop_all(clock.1);
    assert_eq!(stopped.len(), 1);
    clock.wait(100);
    let next = clock.tell(&of_set(1, &sizes, 0)).unwrap();
    assert_eq!((next.room.as_str(), next.id), ("home", 1));
    clock.wait(6_000);
    assert_eq!(clock.tell(&of_set(2, &sizes, 0)), None);
}

#[test]
fn the_same_number_in_two_rooms_is_two_files() {
    let (mut progress, now) = (Progress::default(), Instant::now());
    progress.apply("home", &file(1, 1, 100), false, now);
    progress.apply("work", &file(1, 2, 100), false, now);
    assert_eq!(progress.lines().len(), 2);
}

#[test]
fn a_file_that_comes_again_takes_the_place_of_its_fault() {
    let mut clock = Clock::new();
    clock.tell(&failed(1));
    let again = Transfer {
        name: "1.txt".into(),
        ..file(5, 41, 100)
    };
    clock.tell(&again);
    assert_eq!(clock.0.lines().len(), 1);
    assert_eq!(clock.0.whole(clock.1).state, State::Moving);
}

#[test]
fn nothing_stays_if_its_end_was_lost() {
    let mut clock = Clock::new();
    clock.tell(&file(1, 1, 100));
    assert!(clock.wait(1_000));
    assert!(!clock.wait(200_000));
    clock.tell(&file(2, 1, 100));
    clock.0.clear();
    assert!(!clock.wait(1_000));
}
