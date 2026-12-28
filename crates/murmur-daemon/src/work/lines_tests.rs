use std::io::Write;

use super::*;

fn file(content: &[u8]) -> File {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(content).unwrap();
    file
}

fn source(file: &File) -> Source {
    Source::new(file.try_clone().unwrap()).unwrap()
}

/// Every line as its start and length, over as many requests as it takes.
fn backwards(file: &File) -> (Vec<(u64, u64, bool)>, usize) {
    let (mut found, mut requests) = (Vec::new(), 1);
    let mut from = source(file);
    let mut lines = Backwards::newest(&from);
    loop {
        match lines.next(&mut from).unwrap() {
            Step::Line { start, end, bytes } => {
                assert_eq!(bytes.len() as u64 + 1, end - start);
                found.push((start, end, true));
            }
            Step::TooLong { start, end } => found.push((start, end, false)),
            Step::Paused(place) => {
                requests += 1;
                assert!(requests < 100, "no progress at {place:?}");
                from = source(file);
                lines = Backwards::from(place);
            }
            Step::End(_) => break,
        }
    }
    found.reverse();
    (found, requests)
}

fn forwards(file: &File) -> (Vec<(u64, u64, bool)>, Place) {
    let (mut found, mut requests) = (Vec::new(), 1);
    let mut from = source(file);
    let mut lines = Forwards::from(Place::start_of_line(0));
    loop {
        match lines.next(&mut from).unwrap() {
            Step::Line { start, end, .. } => found.push((start, end, true)),
            Step::TooLong { start, end } => found.push((start, end, false)),
            Step::Paused(place) => {
                requests += 1;
                assert!(requests < 100, "no progress at {place:?}");
                from = source(file);
                lines = Forwards::from(place);
            }
            Step::End(place) => return (found, place),
        }
    }
}

#[test]
fn both_directions_find_the_same_lines() {
    let mega = 1024 * 1024;
    let sizes: [&[usize]; 7] = [
        &[],
        &[0],
        &[1, 0, 0, 5],
        &[CHUNK - 1, CHUNK, CHUNK + 1, 3],
        &[7, 5 * mega, 7],
        &[MAX_LINE - 1, MAX_LINE, MAX_LINE + 1],
        &[30 * mega, 2, 9 * mega],
    ];
    for sizes in sizes {
        for tail in [0, 9, 10 * mega] {
            let mut content = Vec::new();
            let mut expected = Vec::new();
            for size in sizes {
                let start = content.len() as u64;
                content.extend(std::iter::repeat_n(b'x', *size));
                content.push(b'\n');
                let is_whole = *size < MAX_LINE;
                expected.push((start, content.len() as u64, is_whole));
            }
            let complete = content.len() as u64;
            content.extend(std::iter::repeat_n(b'y', tail));
            let file = file(&content);
            let (back, requests) = backwards(&file);
            assert!(requests <= content.len() / MAX_READ as usize + 3);
            let (forth, end) = forwards(&file);
            assert_eq!(forth, expected, "{sizes:?} {tail}");
            if tail < MAX_LINE {
                assert_eq!(back, expected, "{sizes:?} {tail}");
                assert_eq!(end, Place::start_of_line(complete));
            }
        }
    }
}

/// Each line may be the last that fits into what a request reads.
#[test]
fn a_pause_loses_no_line() {
    let line = [vec![b'x'; 700_000], vec![b'\n']].concat();
    let file = file(&line.repeat(40));
    assert_eq!(backwards(&file).0.len(), 40);
    assert_eq!(forwards(&file).0.len(), 40);
}

#[test]
fn a_file_that_shrinks_is_an_error() {
    let file = file(&b"line\n".repeat(100_000));
    let mut from = source(&file);
    file.set_len(10).unwrap();
    assert!(Backwards::newest(&from).next(&mut from).is_err());
}
