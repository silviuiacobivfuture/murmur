//! Drawn questions on a made-up terminal that keeps what is on its screen.

use std::collections::VecDeque;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use jiff::tz::TimeZone;

use super::*;

struct Fake {
    keys: VecDeque<Input>,
    size: (usize, usize),
    lines: Vec<Vec<char>>,
    at: (usize, usize),
    /// What was on the screen before each key.
    shown: Vec<String>,
}

impl Fake {
    /// Characters are typed as they are, and names in angle brackets are keys.
    fn new(size: (usize, usize), typed: &str) -> Self {
        let plain = |code| Input::Key(KeyEvent::new(code, KeyModifiers::NONE));
        let mut keys = VecDeque::new();
        for (index, part) in typed.split(['<', '>']).enumerate() {
            if index % 2 == 0 {
                keys.extend(part.chars().map(|c| plain(KeyCode::Char(c))));
                continue;
            }
            keys.push_back(match part {
                "up" => plain(KeyCode::Up),
                "down" => plain(KeyCode::Down),
                "left" => plain(KeyCode::Left),
                "right" => plain(KeyCode::Right),
                "enter" => plain(KeyCode::Enter),
                "back" => plain(KeyCode::Backspace),
                "esc" => plain(KeyCode::Esc),
                "ctrl-c" => Input::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
                other => panic!("{other}"),
            });
        }
        Self {
            keys,
            size,
            lines: vec![vec![]],
            at: (0, 0),
            shown: vec![],
        }
    }

    fn text(&self) -> String {
        let line = |line: &Vec<char>| line.iter().collect::<String>().trim_end().to_owned();
        self.lines.iter().map(line).collect::<Vec<_>>().join("\n")
    }
}

impl Screen for Fake {
    fn write(&mut self, text: &str) -> io::Result<()> {
        let mut rest = text.chars().peekable();
        while let Some(c) = rest.next() {
            let (row, column) = self.at;
            match c {
                '\r' => self.at.1 = 0,
                '\n' => {
                    self.at.0 += 1;
                    if self.at.0 == self.lines.len() {
                        self.lines.push(vec![]);
                    }
                }
                '\x1b' => {
                    let mut number = String::new();
                    assert_eq!(rest.next(), Some('['));
                    let end = loop {
                        match rest.next().unwrap() {
                            c if c.is_ascii_alphabetic() => break c,
                            c => number.push(c),
                        }
                    };
                    let number = number.parse().unwrap_or(1);
                    match end {
                        'A' => self.at.0 = row.checked_sub(number).expect("above the screen"),
                        'C' => self.at.1 += number,
                        'K' => self.lines[row].truncate(column),
                        'J' => {
                            self.lines[row].truncate(column);
                            self.lines.truncate(row + 1);
                        }
                        'h' | 'l' | 'm' => {}
                        other => panic!("{other}"),
                    }
                }
                c => {
                    let line = &mut self.lines[row];
                    if line.len() <= column {
                        line.resize(column + 1, ' ');
                    }
                    line[column] = c;
                    self.at.1 += 1;
                    assert!(self.at.1 < self.size.0, "too wide: {}", self.text());
                }
            }
        }
        Ok(())
    }

    fn read(&mut self) -> io::Result<Option<Input>> {
        assert!(self.lines.len() < self.size.1, "too high: {}", self.text());
        self.shown.push(self.text());
        Ok(self.keys.pop_front())
    }

    fn size(&self) -> (usize, usize) {
        self.size
    }
}

fn look() -> Look {
    Look {
        color: true,
        shades: true,
        width: Some(80),
        now: 0,
        zone: TimeZone::UTC,
    }
}

const WIDE: (usize, usize) = (80, 24);

fn offers() -> Vec<Offer> {
    vec![
        Offer::new("Look again", "Your session is on another machine."),
        Offer::new("Join by address", "You know it."),
        Offer::new("Create", ""),
    ]
}

fn pick(typed: &str, several: bool) -> (Option<Vec<usize>>, Fake) {
    let mut screen = Fake::new(WIDE, typed);
    let offers = offers();
    let menu = Menu {
        question: "What now?",
        offers: &offers,
        several,
    };
    let answer = choose(&mut screen, &look(), &menu).unwrap();
    (answer, screen)
}

#[test]
fn one_of_several_is_chosen_with_arrows_letters_or_numbers() {
    for (typed, place) in [
        ("<enter>", 0),
        ("<down><enter>", 1),
        ("<up><enter>", 2),
        ("jjk<enter>", 1),
        ("3", 2),
        ("92", 1),
    ] {
        assert_eq!(pick(typed, false).0, Some(vec![place]), "{typed}");
    }
    let (_, screen) = pick("<down><enter>", false);
    assert!(screen.shown[1].contains("›  2  Join by address"));
    assert_eq!(screen.text(), "› What now?  Join by address\n");
}

#[test]
fn stopping_takes_nothing() {
    for typed in ["<esc>", "<ctrl-c>", "<down><esc>", ""] {
        let (answer, screen) = pick(typed, false);
        assert_eq!(answer, None, "{typed}");
        assert_eq!(screen.text(), "› What now?  stopped\n");
    }
}

#[test]
fn several_need_at_least_one() {
    assert_eq!(pick("<enter> 3<enter>", true).0, Some(vec![0, 2]));
    let (_, screen) = pick("<enter> <enter>", true);
    assert!(screen.shown[1].contains("at least one"));
    assert!(screen.shown[2].contains("[x] Look again"));
}

#[test]
fn a_low_or_narrow_terminal_keeps_what_is_chosen_in_view() {
    let many: Vec<_> = (1..=11)
        .map(|n| {
            Offer::new(
                format!("Offer {n}"),
                "What it means, in more words than fit",
            )
        })
        .collect();
    let menu = Menu {
        question: "Which of them would you like to have now?",
        offers: &many,
        several: false,
    };
    // Its size is checked while it is drawn.
    for size in [(30, 9), (44, 12), (200, 8)] {
        let typed = "<down>".repeat(10) + "<enter>";
        let mut screen = Fake::new(size, &typed);
        let answer = choose(&mut screen, &look(), &menu).unwrap();
        assert_eq!(answer, Some(vec![10]));
        for (index, shown) in screen.shown.iter().enumerate() {
            assert!(shown.contains(&format!("Offer {}", index + 1)), "{shown}");
        }
    }
    // Two digits name one after the ninth, and one digit waits for Enter.
    for (typed, place) in [("10", 9), ("1<enter>", 0), ("2", 1)] {
        let mut screen = Fake::new(WIDE, typed);
        let answer = choose(&mut screen, &look(), &menu).unwrap();
        assert_eq!(answer, Some(vec![place]), "{typed}");
    }
}

#[test]
fn yes_or_no_takes_one_key_and_shows_what_enter_means() {
    for (typed, default, answer) in [
        ("y", false, Some(true)),
        ("n", true, Some(false)),
        ("<enter>", true, Some(true)),
        ("<enter>", false, Some(false)),
        ("<left><enter>", false, Some(true)),
        ("<esc>", true, None),
    ] {
        let mut screen = Fake::new(WIDE, typed);
        let given = yes_no(&mut screen, &look(), "Go on?", default).unwrap();
        assert_eq!(given, answer, "{typed}");
        let word = if default { "› Yes" } else { "› No" };
        assert!(screen.shown[0].contains(word), "{}", screen.shown[0]);
    }
}

#[test]
fn a_text_can_be_edited_and_is_checked_before_it_is_taken() {
    let check = |text: &str| match text.contains(' ') {
        true => Err("no spaces".into()),
        false => Ok(()),
    };
    let field = Field {
        question: "Machine name",
        start: "hazel",
        check: &check,
    };
    for (typed, answer) in [
        ("<enter>", Some("hazel")),
        ("<back><back>y<enter>", Some("hazy")),
        ("<left><left><left><left><left>wit<enter>", Some("withazel")),
        (" x<enter><back><back><enter>", Some("hazel")),
        ("<esc>", None),
    ] {
        let mut screen = Fake::new((40, 10), typed);
        let given = edit(&mut screen, &look(), &field).unwrap();
        assert_eq!(given.as_deref(), answer, "{typed}");
    }
    let long = "x".repeat(200) + "<enter>";
    let mut screen = Fake::new((40, 10), &long);
    let given = edit(&mut screen, &look(), &field).unwrap();
    assert_eq!(given.map(|text| text.len()), Some(205));
}

#[test]
fn a_secret_is_never_shown_but_judged_while_it_is_typed() {
    let ask = |typed: &str, rule: Rule| {
        let mut screen = Fake::new(WIDE, typed);
        let given = secret(&mut screen, &look(), "New password: ", rule).unwrap();
        (given, screen.shown.join("\n") + &screen.text())
    };
    let (given, shown) = ask("hunter2<enter>hunter2<enter>", Rule::New(10));
    assert_eq!(given.as_deref(), Some("hunter2hunter2"));
    assert!(!shown.contains("hunter"), "{shown}");
    for text in ["7 characters, 3 more needed", "✓ 14 characters", "•••"] {
        assert!(shown.contains(text), "{text}: {shown}");
    }
    let (given, shown) = ask("abcd<enter>", Rule::Again("abcd"));
    assert_eq!(given.as_deref(), Some("abcd"));
    assert!(shown.contains("3 characters, the same so far"));
    assert!(shown.contains("both are the same"));
    let (given, shown) = ask("abx<enter>", Rule::Again("abcd"));
    assert_eq!(given.as_deref(), Some("abx"));
    assert!(shown.contains("different from the first"));
    assert_eq!(ask("<enter>", Rule::NewOrNone(4)).0.as_deref(), Some(""));
    assert_eq!(ask("<enter>", Rule::Again("")).0.as_deref(), Some(""));
}
