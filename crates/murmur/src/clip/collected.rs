//! One press pastes texts and files that were collected. Most programs take only one of the
//! two from one paste, so they come one after the other. Firefox takes only one file.

use std::path::PathBuf;

use murmur_desktop::press::{self, Act, Focus, Kind, Unpressed};
use murmur_proto::{Failure, Pasted};

use super::{
    hold::keep,
    one_press::{self, Aim, Told, What, just_pressed},
    passing::Passing,
    words::{SAVE, counted, step},
};

/// A program that takes one file from each paste gets no more than this.
const MOST: usize = 20;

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

/// Whether these files come one by one there, since one paste gives only the first.
pub(super) fn goes_apart(aim: &Aim, files: &[PathBuf]) -> bool {
    let takes_one = aim.as_ref().is_ok_and(|focus| focus.kind == Kind::OneFile);
    takes_one && files.len() > 1
}

pub(super) struct Collected {
    /// The texts, joined.
    pub(super) text: Option<String>,
    pub(super) files: Vec<PathBuf>,
    /// How many are joined in `text`.
    pub(super) texts: usize,
}

impl Collected {
    /// `from` is such as "from laptop, just now".
    pub(super) fn paste(
        self,
        aim: Result<(Focus, Passing), Unpressed>,
        from: &str,
    ) -> Result<Told, Failure> {
        let words = Words { all: &self, from };
        let (focus, mut passing) = match aim {
            Ok(aim) => aim,
            Err(why) => {
                keep(&self.together(), &[])?;
                return Ok(words.by_hand(&why));
            }
        };
        let files = Pasted::Files(self.files.clone());
        if let Some(text) = &self.text {
            let is_too_many = focus.kind == Kind::OneFile && self.files.len() > MOST;
            if focus.kind.takes_only_text() || is_too_many {
                let about = format!("{} {from}", texts(self.texts));
                let text = Pasted::Text(text.clone());
                let first = one_press::paste(&focus, passing, &text, &about)?;
                return Ok(words.only_texts(&focus, first));
            }
            if focus.kind == Kind::Files {
                let about = format!("{} {from}", counted(&self.files));
                let first = one_press::paste(&focus, passing, &files, &about)?;
                return Ok(words.only_files(&focus, first));
            }
        } else if self.files.len() > MOST {
            passing.end();
            keep(&files, &[])?;
            return Ok(words.too_many(&focus));
        }

        let saved = passing.saved()?;
        let steps = self.steps(focus.kind);
        for (at, step) in steps.iter().enumerate() {
            passing.offer(step, one_press::is_picture(&focus, step))?;
            // Not if another window is in front now.
            if let Err(why) = press::press(None, &focus, Act::Paste) {
                let (done, left) = self.files.split_at(files_in(&steps[..at]));
                let (told, left) = match at {
                    0 => (words.by_hand(&why), self.together()),
                    _ => (
                        words.stopped(&focus, &why, done, left),
                        Pasted::Files(left.to_vec()),
                    ),
                };
                // The Human still has to paste this.
                passing.offer(&left, false)?;
                passing.keep();
                return Ok(told);
            }
            let pressed = just_pressed();
            if at + 1 == steps.len() {
                let mut told = words.done(&focus, steps.len());
                passing.finish(pressed, saved).add(&mut told);
                return Ok(told);
            }
            if !passing.is_read(pressed) {
                passing.keep();
                return Ok(words.unread(&focus));
            }
        }
        // There is always a step.
        passing.end();
        Ok(words.done(&focus, steps.len()))
    }

    /// What each press pastes.
    fn steps(&self, kind: Kind) -> Vec<Pasted> {
        let text = self.text.iter().map(|text| Pasted::Text(text.clone()));
        let size = match kind {
            Kind::OneFile => 1,
            _ => self.files.len().max(1),
        };
        let files = self.files.chunks(size);
        text.chain(files.map(|files| Pasted::Files(files.to_vec())))
            .collect()
    }

    fn together(&self) -> Pasted {
        let files = self.files.clone();
        match &self.text {
            Some(text) => Pasted::Both {
                text: text.clone(),
                files,
            },
            None => Pasted::Files(files),
        }
    }

    fn texts(&self) -> Option<String> {
        self.text.as_ref().map(|_| texts(self.texts))
    }
}

fn files_in(steps: &[Pasted]) -> usize {
    let counts = steps.iter().map(|step| match step {
        Pasted::Files(files) => files.len(),
        _ => 0,
    });
    counts.sum()
}

/// What the notices say.
struct Words<'a> {
    all: &'a Collected,
    from: &'a str,
}

impl Words<'_> {
    fn files(&self) -> String {
        counted(&self.all.files)
    }

    fn texts(&self) -> String {
        self.all.texts().unwrap_or_default()
    }

    fn about(&self) -> String {
        let all = joined([self.all.texts(), Some(self.files())]);
        format!("{all} {}", self.from)
    }

    fn by_hand(&self, why: &Unpressed) -> Told {
        let (texts, files) = (self.texts(), self.files());
        let keys = press::usual_paste();
        let what = match self.all.text {
            Some(_) => What::Text,
            None => What::Files,
        };
        // On macOS and Windows, murmur can put only one of the two on the clipboard.
        let gives = match cfg!(any(target_os = "macos", windows)) {
            _ if self.all.text.is_none() => String::new(),
            true => format!(
                "{keys} gives the {texts}. To get the {files}, run `murmur paste \
                 --save`."
            ),
            false => format!(
                "{keys} gives the {files} in a browser or a file manager, and the \
                 {texts} in most other programs."
            ),
        };
        Told {
            title: format!("{}: {}", step(None, what), self.about()),
            body: format!("{why} {gives}").trim_end().into(),
            keys: why.code().into(),
            offers: false,
        }
    }

    /// `first`: what came of that paste.
    fn only_texts(&self, focus: &Focus, first: Told) -> Told {
        let takes = match focus.kind.takes_only_text() {
            true => "takes only text",
            false => "takes one file from each paste",
        };
        let (program, files) = (&focus.program, self.files());
        Told {
            body: format!("{SAVE} for the {files}. {program} {takes}. {}", first.body),
            offers: true,
            ..first
        }
    }

    fn only_files(&self, focus: &Focus, first: Told) -> Told {
        Told {
            body: format!(
                "Now press the same keys in a text field for the {}. {} takes only files. {}",
                self.texts(),
                focus.program,
                first.body
            ),
            ..first
        }
    }

    fn too_many(&self, focus: &Focus) -> Told {
        let program = &focus.program;
        Told {
            title: format!("{SAVE}: {}", self.about()),
            body: format!("{program} takes one file from each paste."),
            keys: format!("none in {program}, which takes one file from each paste"),
            offers: true,
        }
    }

    fn unread(&self, focus: &Focus) -> Told {
        let (program, keys) = (&focus.program, focus.keys(Act::Paste));
        Told {
            title: format!("{SAVE}: {}", self.about()),
            body: format!(
                "murmur pressed {keys}, but {program} did not take all of it. You can also press \
                 the key of murmur again."
            ),
            keys: format!("pressed {keys} in {program}, which then read nothing"),
            offers: true,
        }
    }

    fn stopped(&self, focus: &Focus, why: &Unpressed, done: &[PathBuf], left: &[PathBuf]) -> Told {
        let files = (!done.is_empty()).then(|| counted(done));
        let pasted = joined([self.all.texts(), files]);
        let (program, keys) = (&focus.program, focus.keys(Act::Paste));
        Told {
            title: format!("{}: {} is left", step(None, What::Files), counted(left)),
            body: format!("{why} Pasted: {pasted} {}.", self.from),
            keys: format!("pressed {keys} in {program}, then {}", why.code()),
            offers: false,
        }
    }

    fn done(&self, focus: &Focus, times: usize) -> Told {
        let (program, keys) = (&focus.program, focus.keys(Act::Paste));
        Told {
            title: format!("Pasted: {}", self.about()),
            body: format!("murmur pressed {keys} in {program} {times} times."),
            keys: format!("pressed {keys} {times} times in {program}"),
            offers: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::one_press::told, *};

    fn collected(text: Option<&str>) -> Collected {
        Collected {
            text: text.map(str::to_owned),
            files: vec!["/nowhere/a".into(), "/nowhere/b".into()],
            texts: 2,
        }
    }

    fn words(all: &Collected) -> Words<'_> {
        Words {
            all,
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
    fn one_press_pastes_the_texts_and_then_the_files() {
        let all = collected(Some("x"));
        let text = Pasted::Text("x".into());
        let steps = all.steps(Kind::Other);
        assert_eq!(steps, [text.clone(), Pasted::Files(all.files.clone())]);
        // Firefox would take only the first file.
        let steps = all.steps(Kind::OneFile);
        let one = |at: usize| Pasted::Files(vec![all.files[at].clone()]);
        assert_eq!(steps, [text, one(0), one(1)]);
        assert_eq!(files_in(&steps[..2]), 1);
        let firefox = Ok(Focus::for_tests("firefox", Kind::OneFile));
        assert!(goes_apart(&firefox, &all.files));
        assert!(!goes_apart(&firefox, &all.files[..1]));
        let chrome = Ok(Focus::for_tests("chrome", Kind::Other));
        assert!(!goes_apart(&chrome, &all.files));
    }

    #[test]
    fn a_terminal_gets_the_texts_and_an_offer_for_the_files() {
        let focus = Focus::for_tests("kitty", Kind::Terminal);
        let first = told(&focus, What::Text, &Ok(()), "2 texts from laptop, just now");
        let told = words(&collected(Some("x"))).only_texts(&focus, first);
        assert_eq!(told.title, "Pasted: 2 texts from laptop, just now");
        assert!(told.offers && told.body.starts_with("Now press Save it for the 2 files."));
    }

    #[test]
    fn the_notice_says_what_was_pasted_and_what_is_left() {
        let focus = Focus::for_tests("firefox", Kind::OneFile);
        let all = collected(Some("x"));
        let told = words(&all).done(&focus, 3);
        assert_eq!(
            told.title,
            "Pasted: 2 texts and 2 files from laptop, just now"
        );
        let (done, left) = all.files.split_at(1);
        let told = words(&all).stopped(&focus, &Unpressed::Moved, done, left);
        assert_eq!(
            told.title,
            format!(
                "Now press {} in the folder: 1 file is left",
                press::usual_paste()
            )
        );
        let pasted = "Pasted: 2 texts and 1 file from laptop, just now.";
        assert!(told.body.ends_with(pasted), "{}", told.body);
        assert!(told.keys.ends_with("press.moved"));
        let told = words(&all).by_hand(&Unpressed::Off);
        assert!(told.body.contains("2 texts") && told.body.contains("2 files"));
        assert!(words(&all).unread(&focus).offers);
        let files = collected(None);
        let told = words(&files).too_many(&focus);
        assert_eq!(
            told.title,
            "Now press Save it: 2 files from laptop, just now"
        );
    }
}
