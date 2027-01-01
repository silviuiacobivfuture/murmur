use murmur_core::Policy;

use super::*;

const HERE: MachineId = MachineId([1; 32]);
const OTHER: MachineId = MachineId([2; 32]);

fn label(text: &str) -> Label {
    text.parse().unwrap()
}

fn share(level: ShareLevel) -> Share {
    Share {
        human: HumanId(MachineId([9; 32])),
        level,
        machines: BTreeSet::from([HERE]),
        until: Some(1000),
        trusted: BTreeSet::new(),
    }
}

/// One of each, with the lowest level that may do it.
fn acts() -> Vec<(GuestAct, ShareLevel)> {
    let id = EntryId {
        author: HERE,
        sequence: 1,
    };
    let agent = || label("api");
    let text = || "x".to_owned();
    use ShareLevel::{Answer, Full};
    vec![
        (
            GuestAct::Decide {
                message: id,
                allow: true,
            },
            Answer,
        ),
        (
            GuestAct::Reply {
                question: id,
                text: text(),
            },
            Answer,
        ),
        (
            GuestAct::Dialog {
                dialog: id,
                reply: DialogReply::Allow(true),
            },
            Answer,
        ),
        (
            GuestAct::Write {
                agent: agent(),
                text: text(),
            },
            Full,
        ),
        (GuestAct::Interrupt { agent: agent() }, Full),
        (
            GuestAct::Start {
                agent: agent(),
                unasked: false,
            },
            Full,
        ),
        (GuestAct::Stop { agent: agent() }, Full),
        (
            GuestAct::Rename {
                agent: agent(),
                name: label("web"),
            },
            Full,
        ),
        (
            GuestAct::Policy {
                agent: agent(),
                policy: Policy::Ask,
            },
            Full,
        ),
        (GuestAct::Remove { agent: agent() }, Full),
    ]
}

#[test]
fn each_level_does_only_what_it_says() {
    for (act, needs) in acts() {
        for level in ShareLevel::ALL {
            let verdict = share(level).may_act(&act, false, HERE, 999);
            match level >= needs {
                true => assert!(verdict.is_ok(), "{level:?} {act:?}"),
                false => assert_eq!(verdict, Err(ShareRefusal::Level(needs)), "{act:?}"),
            }
        }
    }
}

#[test]
fn nothing_is_done_after_the_end_or_on_another_machine() {
    let full = share(ShareLevel::Full);
    assert_eq!(full.may_look(HERE, 999), Ok(()));
    assert_eq!(full.may_look(HERE, 1000), Err(ShareRefusal::Expired));
    assert_eq!(full.may_look(OTHER, 999), Err(ShareRefusal::OtherMachine));
    for (act, _) in acts() {
        let ended = full.may_act(&act, false, HERE, 1000);
        assert_eq!(ended, Err(ShareRefusal::Expired));
        let other = full.may_act(&act, false, OTHER, 999);
        assert_eq!(other, Err(ShareRefusal::OtherMachine));
    }
}

#[test]
fn the_dangerous_things_ask_the_owner_until_they_trust_them() {
    let agent = || label("api");
    let dangers = [
        (
            GuestAct::Start {
                agent: agent(),
                unasked: true,
            },
            false,
            Danger::StartUnasked,
        ),
        (
            GuestAct::Policy {
                agent: agent(),
                policy: Policy::Auto,
            },
            true,
            Danger::LooserPolicy,
        ),
        (
            GuestAct::Remove { agent: agent() },
            false,
            Danger::RemoveAgent,
        ),
    ];
    for (act, is_looser, danger) in dangers {
        let mut full = share(ShareLevel::Full);
        let asked = full.may_act(&act, is_looser, HERE, 1);
        assert_eq!(asked, Ok(ShareVerdict::AsksOwner(danger)));
        full.trusted.insert(danger);
        let trusted = full.may_act(&act, is_looser, HERE, 1);
        assert_eq!(trusted, Ok(ShareVerdict::Allowed));
        // Trust never raises the level.
        full.level = ShareLevel::Answer;
        let low = full.may_act(&act, is_looser, HERE, 1);
        assert_eq!(low, Err(ShareRefusal::Level(ShareLevel::Full)));
    }
}

#[test]
fn what_is_not_on_the_list_cannot_be_said() {
    for other in [
        r#"{"set_pin":{"pin":"1"}}"#,
        r#"{"copy_text":{"text":"x"}}"#,
        r#""leave""#,
    ] {
        assert!(serde_json::from_str::<GuestAct>(other).is_err());
    }
}
