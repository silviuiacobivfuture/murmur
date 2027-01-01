//! The text of office documents. They are zip files with XML in them.

use std::io::{Cursor, Read};

use quick_xml::{
    Reader,
    escape::resolve_xml_entity,
    events::{BytesStart, Event},
};
use zip::ZipArchive;

use crate::{
    ViewError,
    limits::{MAX_COLUMNS, MAX_DEPTH, MAX_PARTS, MAX_TEXT, MAX_UNPACKED},
    text::shorten,
};

/// One document, and how much more may be unpacked from it.
struct Document {
    zip: ZipArchive<Cursor<Vec<u8>>>,
    left: u64,
}

impl Document {
    fn part(&mut self, name: &str) -> Result<Vec<u8>, ViewError> {
        let part = self.zip.by_name(name);
        let part = part.map_err(|_| ViewError::Unreadable)?;
        let mut bytes = Vec::new();
        // What the file says about the size of a part can be wrong.
        let read = part.take(self.left + 1).read_to_end(&mut bytes);
        read.map_err(|_| ViewError::Unreadable)?;
        self.left = self
            .left
            .checked_sub(bytes.len() as u64)
            .ok_or(ViewError::TooLarge)?;
        Ok(bytes)
    }

    /// Parts such as `ppt/slides/slide7.xml`, in the order of their numbers.
    fn numbered(&self, start: &str) -> Vec<String> {
        let number = |name: &str| {
            let rest = name.strip_prefix(start)?.strip_suffix(".xml")?;
            rest.parse::<u32>().ok()
        };
        let names = self.zip.file_names();
        let mut names: Vec<_> = names
            .filter_map(Result::ok)
            .filter_map(|name| Some((number(&name)?, name.into_owned())))
            .collect();
        names.sort();
        names.into_iter().map(|(_, name)| name).collect()
    }
}

/// The format and the text, and whether there is more of it.
pub(crate) fn read(bytes: Vec<u8>) -> Result<(&'static str, String, bool), ViewError> {
    let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| ViewError::Unreadable)?;
    if zip.len() > MAX_PARTS {
        return Err(ViewError::TooLarge);
    }
    let has = |name: &str| zip.index_for_name(name).is_some();
    let (word, excel) = (has("word/document.xml"), has("xl/workbook.xml"));
    let (slides, open) = (has("ppt/presentation.xml"), has("content.xml"));
    let mut document = Document {
        zip,
        left: MAX_UNPACKED,
    };
    let mut text = String::new();
    let format = if word {
        flowing(&document.part("word/document.xml")?, &mut text)?;
        "docx"
    } else if excel {
        sheets(&mut document, &mut text)?;
        "xlsx"
    } else if slides {
        for (index, name) in document.numbered("ppt/slides/slide").iter().enumerate() {
            if text.len() > MAX_TEXT {
                break;
            }
            heading(&mut text, "Slide", index);
            flowing(&document.part(name)?, &mut text)?;
        }
        "pptx"
    } else if open {
        let kind = document.part("mimetype").unwrap_or_default();
        let kind = String::from_utf8_lossy(&kind);
        open_document(&document.part("content.xml")?, &mut text)?;
        match kind.trim().rsplit('.').next() {
            Some("spreadsheet") => "ods",
            Some("presentation") => "odp",
            _ => "odt",
        }
    } else {
        return Err(ViewError::Unreadable);
    };
    let is_cut = shorten(&mut text);
    Ok((format, text, is_cut))
}

fn heading(text: &mut String, word: &str, index: usize) {
    if index > 0 {
        text.push('\n');
    }
    text.push_str(&format!("{word} {}\n", index + 1));
}

enum Node<'a> {
    Open(&'a BytesStart<'a>),
    Close,
    Text(&'a str),
}

/// Gives each tag, by its name without the prefix, and each text with the tag around it.
/// Ends early once `each` says so. Names that a document defines itself stay unknown, so
/// that none can grow.
fn walk(xml: &[u8], mut each: impl FnMut(&str, Node) -> bool) -> Result<(), ViewError> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().expand_empty_elements = true;
    let mut names: Vec<String> = Vec::new();
    loop {
        let event = reader.read_event().map_err(|_| ViewError::Unreadable)?;
        let here = names.last().map_or("", String::as_str);
        let goes_on = match &event {
            Event::Start(tag) => {
                if names.len() == MAX_DEPTH {
                    return Err(ViewError::Unreadable);
                }
                let name = String::from_utf8_lossy(tag.local_name().into_inner()).into_owned();
                let goes_on = each(&name, Node::Open(tag));
                names.push(name);
                goes_on
            }
            Event::End(_) => {
                let name = names.pop().unwrap_or_default();
                each(&name, Node::Close)
            }
            Event::Text(text) => each(here, Node::Text(&String::from_utf8_lossy(text))),
            Event::CData(text) => each(here, Node::Text(&String::from_utf8_lossy(text))),
            Event::GeneralRef(name) => match name.resolve_char_ref() {
                Ok(Some(c)) => each(here, Node::Text(c.encode_utf8(&mut [0; 4]))),
                _ => {
                    let name = String::from_utf8_lossy(name);
                    resolve_xml_entity(&name).is_none_or(|text| each(here, Node::Text(text)))
                }
            },
            Event::Eof => return Ok(()),
            _ => true,
        };
        if !goes_on {
            return Ok(());
        }
    }
}

/// Texts of Word and PowerPoint, which use the same names.
fn flowing(xml: &[u8], out: &mut String) -> Result<(), ViewError> {
    walk(xml, |name, node| {
        match (name, node) {
            ("t", Node::Text(text)) => out.push_str(text),
            ("tab", Node::Close) => out.push('\t'),
            ("br" | "cr" | "p", Node::Close) => out.push('\n'),
            _ => {}
        }
        out.len() <= MAX_TEXT
    })
}

fn open_document(xml: &[u8], out: &mut String) -> Result<(), ViewError> {
    let mut cells = 0_usize;
    // Texts stand in paragraphs, and everything else there is layout.
    let mut paragraphs = 0_usize;
    walk(xml, |name, node| {
        match (name, node) {
            ("table-cell", Node::Open(_)) => cells += 1,
            ("table-cell", Node::Close) => {
                cells = cells.saturating_sub(1);
                out.push('\t');
            }
            ("table-row", Node::Close) => {
                out.truncate(out.trim_end_matches('\t').len());
                out.push('\n');
            }
            ("p" | "h", Node::Open(_)) => paragraphs += 1,
            ("p" | "h", Node::Close) => {
                paragraphs = paragraphs.saturating_sub(1);
                if cells == 0 {
                    out.push('\n');
                }
            }
            ("tab", Node::Close) => out.push('\t'),
            ("line-break", Node::Close) => out.push('\n'),
            ("s", Node::Close) => out.push(' '),
            (_, Node::Text(text)) if paragraphs > 0 => out.push_str(text),
            _ => {}
        }
        out.len() <= MAX_TEXT
    })
}

fn attribute(tag: &BytesStart, name: &str) -> String {
    let found = tag.try_get_attribute(name).ok().flatten();
    found.map_or_else(String::new, |found| {
        String::from_utf8_lossy(&found.value).into_owned()
    })
}

/// Which column a cell such as `AB12` is in, from 0.
fn column(place: &str) -> Option<usize> {
    let letters = place.bytes().take_while(u8::is_ascii_uppercase);
    let number = letters.take(4).fold(0, |number, letter| {
        number * 26 + usize::from(letter - b'A') + 1
    });
    number.checked_sub(1)
}

fn sheets(document: &mut Document, out: &mut String) -> Result<(), ViewError> {
    let shared = match document.zip.index_for_name("xl/sharedStrings.xml") {
        Some(_) => shared(&document.part("xl/sharedStrings.xml")?)?,
        None => Vec::new(),
    };
    for (index, name) in document.numbered("xl/worksheets/sheet").iter().enumerate() {
        if out.len() > MAX_TEXT {
            break;
        }
        heading(out, "Sheet", index);
        sheet(&document.part(name)?, &shared, out)?;
    }
    Ok(())
}

/// Texts that cells name by their number.
fn shared(xml: &[u8]) -> Result<Vec<String>, ViewError> {
    let mut all = Vec::new();
    walk(xml, |name, node| {
        match (name, node) {
            ("si", Node::Open(_)) => all.push(String::new()),
            ("t", Node::Text(text)) => {
                if let Some(last) = all.last_mut() {
                    last.push_str(text);
                }
            }
            _ => {}
        }
        true
    })?;
    Ok(all)
}

fn sheet(xml: &[u8], shared: &[String], out: &mut String) -> Result<(), ViewError> {
    let (mut value, mut is_shared, mut at) = (String::new(), false, 0);
    // How many cells of this row are written.
    let mut done = 0;
    walk(xml, |name, node| {
        match (name, node) {
            ("row", Node::Open(_)) => done = 0,
            ("row", Node::Close) => out.push('\n'),
            ("c", Node::Open(tag)) => {
                value.clear();
                is_shared = attribute(tag, "t") == "s";
                at = column(&attribute(tag, "r")).unwrap_or(done);
            }
            ("v" | "t", Node::Text(text)) => value.push_str(text),
            ("c", Node::Close) => {
                let number = || value.trim().parse::<usize>().ok();
                let text = match is_shared {
                    true => number().and_then(|number| shared.get(number)),
                    false => Some(&value),
                };
                if let Some(text) = text.filter(|text| !text.is_empty() && at < MAX_COLUMNS) {
                    // The cells before it that are empty are not in the file.
                    out.extend(std::iter::repeat_n('\t', at.saturating_sub(done)));
                    out.push_str(text);
                    done = done.max(at);
                }
            }
            _ => {}
        }
        out.len() <= MAX_TEXT
    })
}
