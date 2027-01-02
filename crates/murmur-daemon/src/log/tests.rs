use super::*;

fn journal(folder: &Path) -> Journal {
    let (journal, problem) = Journal::open(folder);
    assert_eq!(problem, None);
    journal
}

fn texts(journal: &Journal) -> Vec<String> {
    let all = Wanted {
        limit: 100,
        ..Wanted::default()
    };
    let records = journal.log.as_ref().unwrap().read(&all).unwrap();
    records.into_iter().map(|record| record.text).collect()
}

#[test]
fn the_log_says_if_murmur_had_no_time_to_stop() {
    let folder = tempfile::tempdir().unwrap();
    let first = journal(folder.path());
    first.started("1");
    first.stopped(false);
    first.started("2");
    first.started("3");
    let found = texts(&first);
    assert_eq!(
        found[..3],
        ["murmur 1 started", "murmur stopped", "murmur 2 started"]
    );
    assert!(
        found[3].starts_with("murmur ended without a stop"),
        "{found:?}"
    );
    assert_eq!(found[4..], ["murmur 3 started"]);
}

#[test]
fn a_net_is_written_once_and_the_home_folder_is_short() {
    let folder = tempfile::tempdir().unwrap();
    let mut log = journal(folder.path());
    log.home = Some("/home/ann".into());
    log.net(None);
    log.net(None);
    let problem = record(LogLevel::Error, LogPart::Files, "no /home/ann/a.txt".into());
    log.write(problem);
    assert_eq!(texts(&log), ["This machine is on no net now", "no ~/a.txt"]);
}

#[test]
fn sizes_and_times_are_short() {
    assert_eq!(bytes(999), "999 bytes");
    assert_eq!(bytes(2_100_000_000), "2.1 GB");
    assert_eq!(percent(0, 0), "0%");
    assert_eq!(percent(u64::MAX, u64::MAX), "100%");
    assert_eq!(span(Duration::from_millis(20)), "20 ms");
    assert_eq!(span(Duration::from_secs(7300)), "2 h");
}
