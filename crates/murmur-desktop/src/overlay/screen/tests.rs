use murmur_proto::{OnMonitor, Spot};

use super::{
    super::{boxes::tests::card, font::tests::SANS, press::FileId},
    *,
};

struct Desk(Screen, Instant);

impl Desk {
    fn new(settings: ScreenSettings) -> Self {
        Self(Screen::new(SANS, settings).unwrap(), Instant::now())
    }

    fn take(&mut self, command: Command) -> (bool, Option<Press>) {
        let taken = self.0.take(command, self.1);
        self.look();
        taken
    }

    fn look(&mut self) -> Vec<Stack> {
        self.0.stacks(1.0, self.1)
    }

    fn wait(&mut self, millis: u64) -> Vec<Stack> {
        self.1 += Duration::from_millis(millis);
        self.look()
    }

    /// Presses the first thing that does this.
    fn press(&mut self, wanted: impl Fn(&Press) -> bool) -> Vec<Press> {
        let found = self.0.hits.iter().find(|(_, _, hit)| wanted(&hit.press));
        let (place, _, hit) = found.expect("it is on the screen").clone();
        let (x, y, width, height) = hit.area;
        let at = (x + width / 2.0, y + height / 2.0);
        self.0.press(place, at, self.1)
    }
}

fn question(title: &str) -> Command {
    Command::Box {
        card: card(title, true),
    }
}

fn moved(id: u64, done: u64) -> Command {
    Command::Moved {
        room: "home".into(),
        transfer: Box::new(Transfer {
            id,
            direction: Direction::Receiving,
            what: Moving::File,
            machine: "laptop".parse().unwrap(),
            name: format!("{id}.zip"),
            done,
            total: 1_000,
            failed: false,
            picture: None,
            cancelled: false,
            why: None,
            set: None,
        }),
        quiet: false,
    }
}

fn is_yes(press: &Press) -> bool {
    matches!(press, Press::Decide { allow: true, .. })
}

#[test]
fn nothing_is_there_without_a_reason() {
    let mut desk = Desk::new(ScreenSettings::default());
    assert!(desk.look().is_empty());
    assert!(!desk.0.is_busy(desk.1));
}

#[test]
fn a_question_takes_no_press_in_its_first_moment() {
    let mut desk = Desk::new(ScreenSettings::default());
    assert!(desk.take(question("api wants to write")).0);
    assert!(desk.press(is_yes).is_empty());
    desk.wait(400);
    assert!(desk.press(is_yes).is_empty());
    desk.wait(200);
    let pressed = desk.press(is_yes);
    let yes = Press::Decide {
        subject: Subject::Paste,
        allow: true,
    };
    assert_eq!(pressed, [yes]);
    assert!(desk.look().is_empty());
}

#[test]
fn a_card_that_moved_waits_again_and_one_that_stayed_does_not() {
    let mut desk = Desk::new(ScreenSettings::default());
    desk.take(question("first"));
    desk.wait(600);
    // The new one comes after it, so the first one stays where it is.
    desk.take(question("second"));
    assert_eq!(desk.press(is_yes).len(), 1);
    // Now the second one moved up to its place.
    desk.look();
    assert!(desk.press(is_yes).is_empty());
    desk.wait(600);
    assert_eq!(desk.press(is_yes).len(), 1);
}

#[test]
fn a_press_beside_the_buttons_answers_nothing() {
    let mut desk = Desk::new(ScreenSettings::default());
    desk.take(question("first"));
    desk.wait(600);
    let place = desk.0.settings.boxes;
    assert_eq!(desk.0.press(place, (30.0, 12.0), desk.1), [Press::Open]);
    assert!(desk.0.press(place, (-5.0, -5.0), desk.1).is_empty());
}

#[test]
fn a_text_that_cannot_be_drawn_goes_another_way() {
    let mut desk = Desk::new(ScreenSettings::default());
    assert!(!desk.take(question("\u{4f60}\u{597d}")).0);
    assert!(desk.look().is_empty());
}

#[test]
fn files_show_up_and_can_be_stopped() {
    let mut desk = Desk::new(ScreenSettings::default());
    desk.take(moved(1, 10));
    assert!(desk.look().is_empty());
    assert!(desk.0.is_busy(desk.1));
    assert_eq!(desk.wait(800).len(), 1);
    desk.wait(600);
    let stopped = desk.press(|press| *press == Press::StopAll);
    let file = FileId {
        room: "home".into(),
        id: 1,
    };
    assert_eq!(stopped, [Press::Stop(file)]);
}

#[test]
fn each_file_has_its_own_stop_under_the_pointer() {
    let mut desk = Desk::new(ScreenSettings::default());
    desk.take(moved(1, 10));
    desk.take(moved(2, 10));
    let small = desk.wait(800)[0].picture.size;
    desk.0.pointer(Some(desk.0.settings.files));
    desk.look();
    desk.wait(600);
    assert_eq!(small.0, desk.look()[0].picture.size.0);
    let pressed = desk.press(|press| matches!(press, Press::Stop(file) if file.id == 1));
    assert_eq!(pressed.len(), 1);
}

#[test]
fn without_the_card_files_are_not_followed() {
    let mut desk = Desk::new(ScreenSettings {
        progress: false,
        ..ScreenSettings::default()
    });
    desk.take(moved(1, 10));
    assert!(desk.wait(2_000).is_empty());
    assert!(!desk.0.is_busy(desk.1));
}

#[test]
fn both_kinds_at_one_place_are_one_pile() {
    let settings = ScreenSettings::default();
    let mut desk = Desk::new(ScreenSettings {
        boxes: settings.files,
        ..settings
    });
    desk.take(moved(1, 10));
    desk.wait(800);
    desk.take(question("first"));
    let stacks = desk.look();
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0].picture.cards.len(), 2);
    // At the lower edge the first one is at the bottom.
    assert_eq!(stacks[0].picture.cards[1].0, FILES);
}

#[test]
fn a_sample_shows_both_places_asks_nothing_and_goes() {
    let boxes = ScreenPlace {
        spot: Spot::Left,
        monitor: OnMonitor::Main,
        edge: 0,
    };
    let mut desk = Desk::new(ScreenSettings {
        boxes,
        progress: false,
        ..ScreenSettings::default()
    });
    desk.take(Command::Sample);
    assert_eq!(desk.look().len(), 2);
    desk.wait(600);
    // Nobody is asked to stop a file that does not exist.
    assert!(desk.press(|press| *press == Press::StopAll).is_empty());
    assert!(desk.wait(10_000).is_empty());
    assert!(!desk.0.is_busy(desk.1));
}

#[test]
fn nothing_stays_when_the_daemon_ends() {
    let mut desk = Desk::new(ScreenSettings::default());
    desk.take(moved(1, 10));
    desk.take(question("first"));
    desk.wait(1_000);
    desk.take(Command::Clear);
    assert!(desk.look().is_empty());
    assert!(!desk.0.is_busy(desk.1));
}

#[test]
fn commands_survive_the_way_to_the_other_program() {
    let card = card("first", true);
    for command in [Command::Box { card }, moved(1, 10), Command::Sample] {
        let line = serde_json::to_string(&command).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(serde_json::from_str::<Command>(&line).unwrap(), command);
    }
}

/// Pictures for a person: `MURMUR_CARDS=/folder cargo test -p murmur-desktop cards`.
#[test]
fn draws_cards_to_look_at() {
    let Some(folder) = std::env::var_os("MURMUR_CARDS") else {
        return;
    };
    for scale in [1.0, 2.0] {
        let mut desk = Desk::new(ScreenSettings::default());
        desk.take(question("api wants to write to shop"));
        desk.take(Command::Sample);
        desk.wait(800);
        for (index, stack) in desk.0.stacks(scale, desk.1).iter().enumerate() {
            let name = format!("cards-{index}-{scale}.png");
            let file = std::path::Path::new(&folder).join(name);
            stack.picture.pixels.save_png(file).unwrap();
        }
    }
}
