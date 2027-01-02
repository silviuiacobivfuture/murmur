//! The one list of nets, and moving a room, compiled into the binary. The page loads them
//! once somebody opens the settings, or changes a net in a room, see `laterScript` in
//! `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. Only `start.js`, which
/// tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/nets/words.js"),
    include_str!("../page/nets/list.js"),
    include_str!("../page/nets/edit.js"),
    include_str!("../page/nets/move.js"),
    include_str!("../page/nets/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use murmur_core::Label;
    use murmur_proto::{
        MoveFate, MoveMachine, MovePreview, MoveState, NEVER_ACTIVE, NetCondition, RoomMove,
    };

    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 24_000, "{} bytes", SERVED.len());
    }

    /// As it is written in the script, where a name is put in.
    fn has(words: &str) {
        let plain = SCRIPT.replace("\\`", "`").replace("${net}", "office");
        let plain = plain.replace("${to}", "office");
        assert!(plain.contains(words), "{words}");
    }

    #[test]
    fn it_says_what_the_terminal_and_the_window_say() {
        let net: Label = "office".parse().unwrap();
        for state in [
            NetCondition::Active,
            NetCondition::SignedIn,
            NetCondition::NotSignedIn,
            NetCondition::NotTold,
            NetCondition::Silent,
            NetCondition::Unclear,
        ] {
            has(state.words());
            state.about().into_iter().for_each(has);
        }
        for fate in [
            MoveFate::Moves,
            MoveFate::IsThere,
            MoveFate::Stays,
            MoveFate::TakenOff,
            MoveFate::NotSignedIn,
            MoveFate::Off,
            MoveFate::NotTold,
            MoveFate::Silent,
            MoveFate::Unclear,
            MoveFate::NotYours,
        ] {
            has(fate.words());
            if let Some(about) = fate.about(&net) {
                has(&about);
            }
        }
        for step in [
            MoveState::Moving { until: 1 },
            MoveState::There,
            MoveState::WentBack,
            MoveState::Left(MoveFate::IsThere),
        ] {
            has(&step.words());
            if let Some(about) = step.about(&net) {
                has(&about);
            }
        }
        has(NEVER_ACTIVE);
    }

    #[test]
    fn it_warns_as_they_do() {
        let machine = |name: &str, fate| MoveMachine {
            name: name.parse().unwrap(),
            is_this: name == "desk",
            human: None,
            agents: Vec::new(),
            fate,
            loses: vec!["studio".parse().unwrap()],
            seen: None,
        };
        let preview = MovePreview {
            room: "shop".parse().unwrap(),
            id: "07".into(),
            from: None,
            to: "office".parse().unwrap(),
            machines: vec![
                machine("desk", MoveFate::Moves),
                machine("laptop", MoveFate::Off),
            ],
            blocked: None,
            mark: String::new(),
        };
        let warnings = preview.warnings();
        assert_eq!(warnings.len(), 4);
        for line in warnings {
            // How many it are is put in.
            has(line.strip_prefix("1 machine does ").unwrap_or(&line));
        }
        let moving = RoomMove {
            room: "shop".parse().unwrap(),
            to: "office".parse().unwrap(),
            at: 1,
            machines: Vec::new(),
            is_over: true,
            back: None,
        };
        assert_eq!(moving.title(), "The room shop moved to office");
        assert!(SCRIPT.contains("`The room ${room} ${isOver ? 'moved' : 'moves'} to ${to}`"));
    }
}
