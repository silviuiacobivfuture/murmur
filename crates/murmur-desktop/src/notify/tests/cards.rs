use murmur_proto::{BoxStyle, ScreenSettings, TransferSet};

use super::*;
use crate::{
    notify::cards::CardChannel,
    overlay::{BoxCard, Command},
};

#[derive(Default)]
struct Seen {
    boxes: Vec<BoxCard>,
    told: Vec<Command>,
    is_away: bool,
}

#[derive(Clone, Default)]
struct Glass(Arc<Mutex<Seen>>);

impl CardChannel for Glass {
    fn tell(&mut self, command: Command) {
        self.0.lock().unwrap().told.push(command);
    }
    fn show(&mut self, card: BoxCard) -> bool {
        let mut seen = self.0.lock().unwrap();
        if !seen.is_away {
            seen.boxes.push(card);
        }
        !seen.is_away
    }
    fn is_away(&self) -> bool {
        self.0.lock().unwrap().is_away
    }
}

fn with_glass(style: BoxStyle) -> (Setup, Glass) {
    let mut setup = setup();
    let glass = Glass::default();
    setup.notifier.cards.link = Some(Box::new(glass.clone()));
    setup.notifier.set_screen(ScreenSettings {
        style,
        ..ScreenSettings::default()
    });
    setup.fake.log().badge_fails = true;
    (setup, glass)
}

fn approval() -> Activity {
    Activity::ApprovalNeeded(item())
}

#[test]
fn without_a_choice_the_system_shows_the_notifications() {
    let (mut setup, glass) = with_glass(BoxStyle::System);
    let used = setup.notifier.notify(&approval()).unwrap();
    assert_eq!(used, [Channel::SystemNotification]);
    assert!(glass.0.lock().unwrap().boxes.is_empty());
}

#[test]
fn a_box_of_murmur_says_and_offers_the_same() {
    let (mut setup, glass) = with_glass(BoxStyle::Murmur);
    setup.notifier.popups = Popups::Buttons;
    assert_eq!(setup.notifier.notify(&approval()).unwrap(), [Channel::Card]);
    assert!(setup.fake.log().system.is_empty());
    let boxes = glass.0.lock().unwrap().boxes.clone();
    let expected = notice::approval(&item(), &Titles::default(), Popups::Buttons).unwrap();
    assert_eq!(boxes[0].title, expected.title);
    assert_eq!(boxes[0].body, expected.body);
    let buttons = boxes[0].buttons.as_ref().unwrap();
    assert_eq!((buttons.0.as_str(), buttons.1.as_str()), ("Allow", "Deny"));
}

#[test]
fn there_are_no_buttons_if_the_human_wants_none() {
    let (mut setup, glass) = with_glass(BoxStyle::Murmur);
    setup.notifier.notify(&approval()).unwrap();
    assert_eq!(glass.0.lock().unwrap().boxes[0].buttons, None);
}

#[test]
fn what_no_box_can_show_goes_to_the_system() {
    let (mut setup, glass) = with_glass(BoxStyle::Murmur);
    glass.0.lock().unwrap().is_away = true;
    let used = setup.notifier.notify(&approval()).unwrap();
    assert_eq!(used, [Channel::SystemNotification]);
}

#[test]
fn a_pause_holds_back_the_boxes_as_well() {
    let (mut setup, glass) = with_glass(BoxStyle::Murmur);
    setup.fake.log().dunst_paused = true;
    setup.notifier.notify(&approval()).unwrap();
    setup.notifier.notify(&moved(Moving::File, 5)).unwrap();
    assert!(!setup.notifier.show_for("murmur", "Copied.", false));
    let seen = glass.0.lock().unwrap();
    assert!(seen.boxes.is_empty());
    let moved = |one: &Command| matches!(one, Command::Moved { .. });
    assert!(!seen.told.iter().any(moved));
}

#[test]
fn off_stays_off_and_a_hidden_type_stays_hidden() {
    let (mut setup, glass) = with_glass(BoxStyle::Murmur);
    setup.notifier.popups = Popups::Off;
    setup.notifier.notify(&approval()).unwrap();
    setup.notifier.popups = Popups::Simple;
    setup.notifier.hidden = vec![NewsKind::Message];
    setup.notifier.notify(&approval()).unwrap();
    assert!(glass.0.lock().unwrap().boxes.is_empty());
}

#[test]
fn an_answered_question_leaves_the_screen() {
    let (mut setup, glass) = with_glass(BoxStyle::Murmur);
    setup.notifier.answered(Subject::Paste);
    let close = Command::Close {
        subject: Subject::Paste,
    };
    assert!(glass.0.lock().unwrap().told.contains(&close));
}

#[test]
fn a_fault_is_told_once() {
    let (mut setup, glass) = with_glass(BoxStyle::System);
    setup.notifier.in_room("home");
    let failed = Transfer {
        failed: true,
        ..transfer(Moving::File, 5)
    };
    let used = setup.notifier.notify(&Activity::Moved(failed.clone()));
    assert_eq!(used.unwrap(), [Channel::Card]);
    assert!(setup.fake.log().system.is_empty());
    let told = Command::Moved {
        room: "home".into(),
        transfer: Box::new(failed),
        quiet: false,
    };
    assert!(glass.0.lock().unwrap().told.contains(&told));
}

#[test]
fn a_file_that_is_there_at_once_is_told_as_before() {
    let (mut setup, _) = with_glass(BoxStyle::System);
    let used = setup.notifier.notify(&moved(Moving::File, 10)).unwrap();
    assert_eq!(used, [Channel::SystemNotification]);
}

#[test]
fn the_badge_stays_as_it_is() {
    let (mut setup, glass) = with_glass(BoxStyle::System);
    setup.fake.log().badge_fails = false;
    let used = setup.notifier.notify(&moved(Moving::File, 5)).unwrap();
    assert_eq!(used, [Channel::CursorBadge]);
    assert!(!glass.0.lock().unwrap().told.is_empty());
}

#[test]
fn a_clip_is_no_file() {
    let (mut setup, glass) = with_glass(BoxStyle::System);
    setup.notifier.notify(&moved(Moving::Clip, 5)).unwrap();
    let moved = |one: &Command| matches!(one, Command::Moved { .. });
    assert!(!glass.0.lock().unwrap().told.iter().any(moved));
}

#[test]
fn a_set_survives_on_its_way_to_the_card() {
    let set = TransferSet::of(1, &[10, 10], 1);
    assert_eq!(set.map(|set| (set.at, set.of, set.total)), Some((2, 2, 20)));
}

#[test]
fn files_that_no_program_takes_can_be_saved_in_either_look() {
    for style in [BoxStyle::Murmur, BoxStyle::System] {
        let (mut setup, glass) = with_glass(style);
        setup.notifier.popups = Popups::Buttons;
        let used = setup
            .notifier
            .offer_files("Now press Save it: 1 file", "Save it.");
        if style == BoxStyle::System {
            assert_eq!(used.unwrap(), Some(Channel::SystemNotification));
            continue;
        }
        assert_eq!(used.unwrap(), Some(Channel::Card));
        let seen = glass.0.lock().unwrap();
        let words = Some(("Save it".into(), "Save and show".into()));
        assert_eq!(seen.boxes[0].buttons, words);
    }
}

#[test]
fn a_box_of_murmur_helps_if_the_system_shows_nothing() {
    let (mut setup, glass) = with_glass(BoxStyle::System);
    setup.fake.log().system_fails = true;
    let used = setup.notifier.tell("Shared: 1 file", "").unwrap();
    assert_eq!(used, Some(Channel::Card));
    assert_eq!(glass.0.lock().unwrap().boxes.len(), 1);
    // The Human has to know that the system shows nothing.
    let missed = setup.notifier.take_missed().unwrap();
    assert_eq!(missed.code, "notify.unavailable");
    // Nothing is left: the next command says it.
    glass.0.lock().unwrap().is_away = true;
    let used = setup.notifier.tell("Shared: 1 file", "").unwrap();
    assert!(matches!(
        used,
        Some(Channel::NextCommand | Channel::StatusBar)
    ));
}
