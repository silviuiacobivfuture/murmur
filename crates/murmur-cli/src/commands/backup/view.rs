//! What the commands about backups print. The words are those of the window, see
//! `murmur_proto::Forms`.

use jiff::Timestamp;
use murmur_core::Label;
use murmur_proto::{BackupMade, BackupState, Forms, LostPreview, RestorePreview};

use crate::{
    look::{Look, Tone},
    text::{bytes, clean},
};

fn at(look: &Look, millis: u64) -> String {
    let at = i64::try_from(millis).unwrap_or(i64::MAX);
    let at = Timestamp::from_millisecond(at).unwrap_or_default();
    let at = look.zone.to_datetime(at);
    at.strftime("%Y-%m-%d %H:%M").to_string()
}

pub(super) fn names(all: &[Label]) -> String {
    clean(&murmur_proto::names_of(all))
}

pub(super) fn made(made: &BackupMade) -> String {
    let file = made.file.display();
    let size = bytes(made.bytes);
    format!("The backup is ready: {file} ({size}). {}", made.has.words())
}

fn lists<'a>(look: &Look, all: impl IntoIterator<Item = (&'a str, Vec<String>)>) -> String {
    let mut text = String::new();
    for (title, lines) in all {
        text += &format!("{}\n", look.heading(title));
        for line in lines {
            text += &format!("  {}\n", look.commands(Tone::Plain, &clean(&line)));
        }
        text.push('\n');
    }
    text
}

pub(super) fn state(look: &Look, state: &BackupState) -> String {
    let at = |millis| at(look, millis);
    let forms = Forms {
        at: &at,
        size: &bytes,
    };
    let auto = &state.auto;
    let mut lines = vec![match auto.on {
        true => "On: murmur makes one each day. `murmur backup auto off` stops it.".to_owned(),
        false => "Off. `murmur backup auto on` turns them on.".to_owned(),
    }];
    lines.extend(state.words(forms));
    if auto.on && auto.files {
        lines.push("With sent and received files.".into());
    }
    let files = state.files.iter().map(|file| {
        let of = file.of.as_ref();
        let of = of.map_or_else(String::new, |of| format!("  of {of}"));
        let size = bytes(file.bytes);
        format!("{}  {size}  {}{of}", at(file.at), file.file.display())
    });
    let mut all = vec![("Automatic backups", lines)];
    if !state.files.is_empty() {
        all.push(("Backups on this machine", files.collect()));
    }
    lists(look, all)
}

/// What is in the file, and what a restore does here.
pub(super) fn preview(look: &Look, preview: &RestorePreview, is_through: bool) -> String {
    let at = |millis| at(look, millis);
    let forms = Forms {
        at: &at,
        size: &bytes,
    };
    lists(look, preview.words(forms, is_through))
}

pub(super) fn lost(look: &Look, lost: &LostPreview) -> String {
    let at = |millis| at(look, millis);
    let forms = Forms {
        at: &at,
        size: &bytes,
    };
    lists(look, lost.words(forms))
}
