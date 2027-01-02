//! One press pastes texts and files that were collected. Most programs take only one of the
//! two from one paste, so they come one after the other.

use std::{path::PathBuf, time::Instant};

use murmur_desktop::press::{self, Act, Focus, Kind, Unpressed};
use murmur_proto::{Failure, Pasted};

use super::{
    hold::{AS_PICTURE, MARKED, keep, keep_watched},
    one_press::{self, Aim, Told, What, ready, told},
    words::counted,
};

pub(super) fn texts(count: usize) -> String {
    match count {
        1 => "1 text".into(),
        _ => format!("{count} texts"),
    }
}

fn joined(parts: [Option<String>; 2]) -> String {
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    parts.join(" and ")
}

/// Such as "3 texts and 2 files". A folder counts as a file.
pub(super) fn both(text_count: usize, files: usize) -> String {
    let files = match files {
        0 => None,
        1 => Some("1 file".into()),
        _ => Some(format!("{files} files")),
    };
    joined([(text_count > 0).then(|| texts(text_count)), files])
}

pub(super) fn with_files(text_count: usize, files: &[PathBuf]) -> String {
    joined([Some(texts(text_count)), Some(counted(files))])
}

pub(super) struct Both {
    pub(super) text: String,
    pub(super) files: Vec<PathBuf>,
    /// How many are joined in `text`.
    pub(super) texts: usize,
}

impl Both {
    /// `from` is such as "from laptop, just now".
    pub(super) fn paste(self, aim: Aim, from: &str) -> Result<Told, Failure> {
        let words = Words {
            texts: texts(self.texts),
            files: counted(&self.files),
            from,
        };
        let focus = match aim {
            Ok(focus) => focus,
            Err(why) => {
                keep(&self.together(), &[])?;
                return Ok(words.by_hand(&why));
            }
        };
        let is_marked = focus.kind.pastes_marked();
        let text = Pasted::Text(self.text.clone());
        if focus.kind.takes_only_text() {
            keep(&text, if is_marked { &[MARKED] } else { &[] })?;
            let pressed = press::press(None, &focus, Act::Paste);
            return Ok(words.only_texts(&focus, &pressed));
        }
        let files = Pasted::Files(self.files.clone());
        if focus.kind == Kind::Files {
            keep(&files, &[])?;
            let pressed = press::press(None, &focus, Act::Paste);
            return Ok(words.only_files(&focus, &pressed));
        }

        let watched = keep_watched(&text)?;
        if let Err(why) = press::press(None, &focus, Act::Paste) {
            keep(&self.together(), &[])?;
            return Ok(words.by_hand(&why));
        }
        // The key is pressed already, and a fast program may read before this.
        let pressed = Instant::now();
        let pressed = pressed.checked_sub(press::PRESSING).unwrap_or(pressed);
        if !watched.is_read(pressed) {
            return Ok(words.unread(&focus));
        }
        let as_picture = one_press::what(&Ok(focus.clone()), &files) == What::Picture;
        keep(&files, if as_picture { &[AS_PICTURE] } else { &[] })?;
        // Not if another window is in front now.
        let second = press::press(None, &focus, Act::Paste);
        Ok(words.twice(&focus, &second))
    }

    fn together(&self) -> Pasted {
        Pasted::Both {
            text: self.text.clone(),
            files: self.files.clone(),
        }
    }
}

/// What the notices say.
struct Words<'a> {
    texts: String,
    files: String,
    from: &'a str,
}

impl Words<'_> {
    fn all(&self) -> String {
        format!("{} and {} {}", self.texts, self.files, self.from)
    }

    fn by_hand(&self, why: &Unpressed) -> Told {
        // There, the system keeps only one of the two.
        let gives = match cfg!(any(target_os = "macos", windows)) {
            true => format!(
                "Your keys for paste give the {}. To get the {}, run `murmur paste --save`.",
                self.texts, self.files
            ),
            false => format!(
                "Your keys for paste give the {} in a text field, and the {} in a file manager.",
                self.texts, self.files
            ),
        };
        Told {
            title: ready(&self.all()),
            body: format!("{why} {gives}"),
            keys: why.code().into(),
            offers: false,
        }
    }

    fn only_texts(&self, focus: &Focus, pressed: &Result<(), Unpressed>) -> Told {
        let first = told(focus, pressed, &format!("{} {}", self.texts, self.from));
        Told {
            body: format!(
                "{} {} takes only text, so save the {}.",
                first.body, focus.program, self.files
            ),
            offers: true,
            ..first
        }
    }

    fn only_files(&self, focus: &Focus, pressed: &Result<(), Unpressed>) -> Told {
        let first = told(focus, pressed, &format!("{} {}", self.files, self.from));
        Told {
            body: format!(
                "{} {} takes only files. To paste the {}, press the same keys in a text field.",
                first.body, focus.program, self.texts
            ),
            ..first
        }
    }

    fn unread(&self, focus: &Focus) -> Told {
        let keys = focus.keys(Act::Paste);
        let program = &focus.program;
        Told {
            title: ready(&self.all()),
            body: format!(
                "murmur pressed {keys}, but {program} did not take the {}. Save the {}, or press \
                 the keys of murmur again.",
                self.texts, self.files
            ),
            keys: format!("pressed {keys} in {program}, which read nothing"),
            offers: true,
        }
    }

    fn twice(&self, focus: &Focus, second: &Result<(), Unpressed>) -> Told {
        let keys = focus.keys(Act::Paste);
        let program = &focus.program;
        match second {
            Ok(()) => Told {
                title: format!("Pasted: {}", self.all()),
                body: format!("murmur pressed {keys} in {program} two times."),
                keys: format!("pressed {keys} two times in {program}"),
                offers: false,
            },
            Err(why) => Told {
                title: format!("Pasted: {} {}", self.texts, self.from),
                body: format!(
                    "{why} The {} are on the clipboard now. Paste them as usual.",
                    self.files
                ),
                keys: format!("pressed {keys} in {program}, then {}", why.code()),
                offers: false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Words<'static> {
        Words {
            texts: texts(2),
            files: "2 files".into(),
            from: "from laptop, just now",
        }
    }

    #[test]
    fn a_collection_says_how_many_of_each() {
        assert_eq!(both(3, 2), "3 texts and 2 files");
        assert_eq!(both(1, 0), "1 text");
        assert_eq!(both(0, 1), "1 file");
        assert_eq!(with_files(1, &["/nowhere".into()]), "1 text and 1 file");
    }

    #[test]
    fn a_terminal_gets_the_texts_and_an_offer_for_the_files() {
        let focus = Focus::for_tests("kitty", Kind::Terminal);
        let told = words().only_texts(&focus, &Ok(()));
        assert_eq!(told.title, "Pasted: 2 texts from laptop, just now");
        assert!(told.offers && told.body.ends_with("so save the 2 files."));
    }

    #[test]
    fn both_come_with_one_press_or_the_notice_says_what_is_left() {
        let focus = Focus::for_tests("firefox", Kind::Other);
        let told = words().twice(&focus, &Ok(()));
        assert_eq!(
            told.title,
            "Pasted: 2 texts and 2 files from laptop, just now"
        );
        let told = words().twice(&focus, &Err(Unpressed::Moved));
        assert_eq!(told.title, "Pasted: 2 texts from laptop, just now");
        assert!(told.body.contains("The 2 files are on the clipboard"));
        assert!(told.keys.ends_with("press.moved"));
        let told = words().by_hand(&Unpressed::Off);
        assert!(told.body.contains("2 texts") && told.body.contains("2 files"));
        assert!(words().unread(&focus).offers);
    }
}
