//! The process that looks into a file. It gets the file on its standard input, writes what
//! it found to its standard output, and opens nothing else. If a file makes it crash or
//! work without end, only this process is gone.

use std::io::{self, Read, Write};

use crate::{
    Content, Kind, View, ViewError, kind,
    kind::HEAD,
    limits::{MAX_FILE, MAX_TEXT},
    office, pdf, table, text,
};

/// The first argument of the program for this. `Viewer` gives the others.
pub const COMMAND: &str = "view-file";
pub(crate) const ABOUT: &str = "about";
pub(crate) const PAGE: &str = "page";

/// Some documents have many things in each other.
const STACK: usize = 32 * 1024 * 1024;

/// Does what the arguments of the program say, if they are of this command. Returns the
/// code that the program must end with. Call it before anything else starts.
pub fn run(arguments: &[String]) -> Option<u8> {
    let [_, command, rest @ ..] = arguments else {
        return None;
    };
    if command != COMMAND {
        return None;
    }
    confine();
    let rest = rest.to_vec();
    let work = std::thread::Builder::new().stack_size(STACK);
    let work = work.spawn(move || answer(&rest));
    let answer = work.ok().and_then(|work| work.join().ok());
    Some(match answer.unwrap_or(Err(ViewError::Unreadable)) {
        Ok(answer) => {
            let mut out = io::stdout().lock();
            let written = out.write_all(&answer).and_then(|()| out.flush());
            u8::from(written.is_err())
        }
        Err(error) => error.exit_code(),
    })
}

/// Less memory and time, no files, and no copy of the memory on the disk after a crash. A
/// system that does not know one of these still has the time limit of `Viewer`.
#[cfg(unix)]
fn confine() {
    use crate::limits::{MAX_MEMORY, PATIENCE};
    use rustix::process::{Resource, Rlimit, setrlimit};
    for (what, most) in [
        (Resource::As, MAX_MEMORY),
        (Resource::Cpu, PATIENCE.as_secs() + 1),
        (Resource::Fsize, 0),
        (Resource::Core, 0),
    ] {
        let limit = Rlimit {
            current: Some(most),
            maximum: Some(most),
        };
        let _ = setrlimit(what, limit);
    }
}

#[cfg(not(unix))]
fn confine() {}

fn answer(arguments: &[String]) -> Result<Vec<u8>, ViewError> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let mut input = io::stdin().lock();
    match arguments[..] {
        [ABOUT, name] => {
            let view = look(name, &mut input)?;
            serde_json::to_vec(&view).map_err(|_| ViewError::Unreadable)
        }
        [PAGE, number, width] => {
            let number = number.parse().map_err(|_| ViewError::NoPage)?;
            let width = width.parse().map_err(|_| ViewError::Unreadable)?;
            pdf::page(whole(Vec::new(), &mut input)?, number, width)
        }
        _ => Err(ViewError::Unreadable),
    }
}

fn read(input: &mut impl Read, most: u64, into: &mut Vec<u8>) -> Result<(), ViewError> {
    let read = input.take(most).read_to_end(into);
    read.map(drop).map_err(|_| ViewError::Unreadable)
}

/// The rest of a file, after its start.
fn whole(mut start: Vec<u8>, input: &mut impl Read) -> Result<Vec<u8>, ViewError> {
    read(input, MAX_FILE + 1 - start.len() as u64, &mut start)?;
    match start.len() as u64 > MAX_FILE {
        true => Err(ViewError::TooLarge),
        false => Ok(start),
    }
}

/// What to show of a file. `Viewer` fills in its real size.
pub(crate) fn look(name: &str, input: &mut impl Read) -> Result<View, ViewError> {
    let mut start = Vec::new();
    read(input, MAX_TEXT as u64 + 1, &mut start)?;
    let (mut cut, mut exact) = (false, false);
    let kind = kind(name, &start[..start.len().min(HEAD)]);
    let content = match kind {
        Kind::Picture => Content::Picture,
        Kind::Sound => Content::Sound,
        Kind::Video => Content::Video,
        Kind::Other => Content::Other,
        Kind::Pdf => {
            let (pages, more) = pdf::pages(whole(start, input)?)?;
            cut = more;
            Content::Pdf { pages }
        }
        Kind::Office => {
            let (format, text, more) = office::read(whole(start, input)?)?;
            cut = more;
            let format = format.into();
            Content::Office { format, text }
        }
        Kind::Markdown | Kind::Table | Kind::Code(_) | Kind::Text => {
            let found = text::read(&start, false);
            (cut, exact) = (found.cut, found.exact);
            let text = found.text;
            match kind {
                Kind::Markdown => Content::Markdown { text },
                Kind::Code(language) => Content::Code {
                    language: language.into(),
                    text,
                },
                Kind::Table => {
                    let table = table::read(name, &text);
                    cut |= table.cut;
                    exact &= table.exact;
                    Content::Table {
                        separator: table.separator,
                        rows: table.rows,
                    }
                }
                _ => Content::Text { text },
            }
        }
    };
    Ok(View {
        name: name.into(),
        size: 0,
        cut,
        exact,
        content,
    })
}
