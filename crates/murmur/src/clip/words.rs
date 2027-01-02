//! What the commands of the clipboard say about what they did.

use std::{cell::Cell, path::PathBuf};

use murmur_cli::exit;
use murmur_desktop::press::{self, Act, Focus, Unpressed};
use murmur_proto::{ClipboardUse, Status};

use super::{
    one_press::{self, What},
    passing::After,
};
use crate::{
    Outcome,
    companion::{self, Heard},
    hotkeys::stream,
};

/// For the log: how the Human was told.
pub(super) fn note(used: &mut ClipboardUse, heard: Heard) {
    (used.told, used.untold) = (heard.how, heard.why);
}

/// What a text is called in a notice, which never shows the text itself.
pub(super) fn characters(text: &str) -> String {
    match text.chars().count() {
        1 => "text, 1 character".into(),
        count => format!("text, {count} characters"),
    }
}

pub(super) fn counted(files: &[PathBuf]) -> String {
    let folders = files.iter().filter(|path| path.is_dir()).count();
    let named = |count, one: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {one}s")),
    };
    let both = [
        named(files.len() - folders, "file"),
        named(folders, "folder"),
    ];
    both.into_iter().flatten().collect::<Vec<_>>().join(" and ")
}

/// Longer names are cut in a notice.
const NAME: usize = 60;

/// The files by name, as a notice says it. The log only has how many there were.
pub(super) fn named(files: &[PathBuf]) -> String {
    let Some(first) = files.first() else {
        return counted(files);
    };
    let name = first.file_name().unwrap_or(first.as_os_str());
    let name = name.to_string_lossy();
    let mut shown: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(NAME)
        .collect();
    if name.chars().count() > NAME {
        shown.push('…');
    }
    match files.len() - 1 {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// The step that is left for the Human, with the keys of that place. Each notice begins with it,
/// since whoever reads only that must not wait for what never comes.
pub(super) fn step(focus: Option<&Focus>, what: What) -> String {
    match (focus, what) {
        (Some(focus), _) => {
            format!("Now press {} in {}", focus.keys(Act::Paste), focus.program)
        }
        (None, What::Files) => format!("Now press {} in the folder", press::usual_paste()),
        (None, _) => format!("Now press {}", press::usual_paste()),
    }
}

/// The same if the program takes no files, and the notice has buttons that save them.
pub(super) const SAVE: &str = "Now press Save it";

/// Where the buttons cannot be shown.
pub(super) const SAVE_BY_COMMAND: &str = "Now run `murmur paste --save`";

/// How what was shared came to be there.
pub(super) struct Shared {
    pub(super) what: String,
    /// What was marked could not be copied, so this is older.
    pub(super) why: Option<Unpressed>,
    /// When it was copied first, if it was shared before.
    pub(super) before: Option<u64>,
    pub(super) after: After,
}

impl Shared {
    fn title(&self) -> String {
        let what = &self.what;
        match self.before {
            Some(at) => format!("Shared again: {what}, copied {}", one_press::ago(at)),
            None => format!("Shared: {what}"),
        }
    }

    fn body(&self, status: Option<&Status>) -> String {
        let mut body = match (&self.why, self.before) {
            (Some(why), _) => format!("This is what you copied before. {why}"),
            (None, Some(_)) => NOTHING_NEW.into(),
            (None, None) => whereto(status),
        };
        self.after.add_to(&mut body);
        body
    }

    pub(super) async fn tell(self, notify: bool, used: &mut ClipboardUse) -> Outcome {
        match self.before {
            Some(_) => println!("{}. {NOTHING_NEW}", self.title()),
            None => println!("Shared with your other machines: {}.", self.what),
        }
        if notify {
            let title = self.title();
            let news = stream::news();
            let is_said = Cell::new(false);
            let body = |status: Option<&Status>| {
                is_said.set(true);
                let all = [Some(self.body(status)), news.clone()];
                let all = all.into_iter().flatten().filter(|one| !one.is_empty());
                all.collect::<Vec<_>>().join(" ")
            };
            let heard = companion::tell_if_wanted(&title, body).await;
            if news.is_some() && is_said.get() && heard.why.is_none() {
                stream::was_told();
            }
            note(used, heard);
        }
        Ok(exit::OK)
    }
}

const NOTHING_NEW: &str = "Nothing new was marked or copied since.";

fn whereto(status: Option<&Status>) -> String {
    let Some(status) = status else {
        return String::new();
    };
    let mut others = status.machines.iter().filter(|machine| !machine.is_this);
    if others.any(|machine| machine.online) {
        "On your other machine, press its keys for paste.".into()
    } else {
        "No other machine is online now. They get it when they are back.".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_names_the_files() {
        let files = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(named(&files(&["/p/1.svg"])), "1.svg");
        assert_eq!(
            named(&files(&["/p/1.svg", "/p/b", "/p/c"])),
            "1.svg and 2 more"
        );
        assert_eq!(named(&files(&["/p/a\u{1b}b"])), "ab");
        let long = named(&files(&[&format!("/p/{}", "ž".repeat(61))]));
        assert_eq!(long, format!("{}…", "ž".repeat(60)));
    }

    #[test]
    fn an_older_copy_says_so() {
        let shared = |why, before| Shared {
            what: "1.svg".into(),
            why,
            before,
            after: After::Same,
        };
        let new = shared(None, None);
        assert_eq!(new.title(), "Shared: 1.svg");
        let again = shared(None, Some(u64::MAX));
        assert_eq!(again.title(), "Shared again: 1.svg, copied just now");
        assert_eq!(again.body(None), NOTHING_NEW);
        // murmur could not look, so it does not say that nothing was marked.
        let unknown = shared(Some(Unpressed::NoFocus), Some(0));
        assert!(
            unknown
                .body(None)
                .starts_with("This is what you copied before.")
        );
    }
}
