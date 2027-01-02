use super::*;

fn label(name: &str) -> Label {
    name.parse().unwrap()
}

fn reached(to: &str, reached: bool) -> ReachCell {
    ReachCell {
        to: label(to),
        how: Reached {
            machine: MachineId([1; 32]),
            reached,
            micros: None,
            loss: 0,
            direct: None,
            since: 5,
            code: String::new(),
        },
    }
}

fn machine(name: &str, to: Vec<ReachCell>) -> MachineLook {
    MachineLook {
        machine: label(name),
        level: LogLevel::Info,
        says: String::new(),
        away: None,
        why: None,
        at: Some(1),
        signs: None,
        points: Vec::new(),
        gaps: Vec::new(),
        to,
        is_old: false,
    }
}

fn away(name: &str, gone: Gone) -> MachineLook {
    let words = gone.words(&label(name));
    let why = WhyGone {
        machine: label(name),
        gone: Some(gone),
        since: 7,
        what: words.what,
        means: words.means,
        next: words.next,
        facts: Vec::new(),
    };
    MachineLook {
        away: Some(7),
        why: Some(why),
        is_old: true,
        ..machine(name, Vec::new())
    }
}

fn titles(machines: &[MachineLook]) -> Vec<String> {
    notes(machines).into_iter().map(|note| note.title).collect()
}

#[test]
fn the_sentence_on_top_says_where_the_cause_is() {
    let desk = || machine("desk", vec![reached("laptop", true), reached("shop", true)]);
    let laptop = machine("laptop", vec![reached("desk", true), reached("shop", true)]);
    let shop = machine("shop", vec![reached("desk", true), reached("laptop", true)]);
    assert_eq!(titles(&[desk()]), ["This is your only machine"]);
    assert_eq!(
        titles(&[desk(), laptop.clone(), shop.clone()]),
        ["All your machines reach each other"]
    );
    // One pair.
    let blocked = machine(
        "laptop",
        vec![reached("desk", true), reached("shop", false)],
    );
    let found = notes(&[desk(), blocked, shop.clone()]);
    assert_eq!(found[0].title, "laptop does not reach shop");
    assert!(found[0].text.contains("between the two"), "{found:?}");
    assert_eq!((found.len(), found[0].since), (1, 5));
    // The net of this machine hides what the others do.
    let gone = [
        away("laptop", Gone::HereOffline),
        away("shop", Gone::HereOffline),
    ];
    let [one, two] = gone;
    assert_eq!(
        titles(&[desk(), one, two]),
        ["This machine reaches none of your machines"]
    );
    // One machine that is away is no problem of the way to it.
    let missed = machine(
        "laptop",
        vec![reached("desk", true), reached("shop", false)],
    );
    assert_eq!(
        titles(&[desk(), missed, away("shop", Gone::SwitchedOff)]),
        ["shop was switched off"]
    );
}

#[test]
fn what_nobody_said_is_not_known() {
    let desk = machine("desk", vec![reached("laptop", true)]);
    let silent = MachineLook {
        is_old: true,
        ..machine("laptop", vec![reached("desk", false)])
    };
    assert_eq!(
        titles(&[desk, silent]),
        ["Not known: whom laptop can reach"],
        "old signs prove nothing, and it is not said that all is well"
    );
}

#[test]
fn much_loss_is_told_without_a_cause() {
    let mut cell = reached("laptop", true);
    cell.how.loss = 120;
    let found = notes(&[
        machine("desk", vec![cell]),
        machine("laptop", vec![reached("desk", true)]),
    ]);
    assert_eq!(found[0].title, "desk loses much on the way to laptop");
    assert!(found[0].text.contains("12 %") && found[0].text.contains("not known"));
}

#[test]
fn a_machine_that_is_here_says_what_is_near_its_limit() {
    let signs = Signs {
        memory: 970,
        battery: Some(3),
        uptime: 3 * 86_400,
        ..Signs::default()
    };
    let (level, says) = here(Some(&signs));
    assert_eq!(level, LogLevel::Warning);
    assert_eq!(
        says,
        "It is here. Its memory is almost full. Its battery is almost empty."
    );
    let well = Signs {
        uptime: 3 * 86_400,
        ..Signs::default()
    };
    assert_eq!(
        here(Some(&well)).1,
        "It is here. The computer is on for 3 days."
    );
    assert_eq!(here(None).1, "It is here. It was not measured yet.");
}
