//! Backups, and a machine that is lost, compiled into the binary. The page loads them once
//! somebody opens the settings or the page of a machine, see `laterScript` in
//! `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. Only `start.js`, which
/// tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/backup/words.js"),
    include_str!("../page/backup/settings.js"),
    include_str!("../page/backup/sheets.js"),
    include_str!("../page/backup/fields.js"),
    include_str!("../page/backup/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use murmur_proto::{NOT_IN_BACKUP, RoomFate, THIEF_READS};

    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 24_000, "{} bytes", SERVED.len());
    }

    #[test]
    fn it_says_what_the_terminal_and_the_window_say() {
        let fates = [
            RoomFate::Stays,
            RoomFate::Back,
            RoomFate::FromOthers,
            RoomFate::Invite,
        ];
        let fates = fates.map(RoomFate::words);
        for words in NOT_IN_BACKUP.iter().chain(&THIEF_READS).chain(&fates) {
            assert!(SCRIPT.contains(&format!("'{words}'")), "{words}");
        }
    }
}
