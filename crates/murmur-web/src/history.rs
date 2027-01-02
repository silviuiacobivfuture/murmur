//! Messages and clips, a page at a time, and single ones in full.

use murmur_core::{Address, MachineId, Timestamp};
use murmur_proto::{EntryId, Event, Item, Reply, Request};
use serde::Serialize;

use crate::{
    WebError,
    daemon::{Daemon, unexpected},
    respond::{Response, json},
};

const MAX_PAGE: u16 = 200;
/// Longer texts are cut, so one large clip cannot stall a phone. The page asks
/// for the whole of one when it is needed. Messages waiting for approval are
/// part of the status and always whole.
const MAX_TEXT: usize = 4_000;
/// Entries that can share a timestamp: at most one from each machine.
const SAME_TIME: u16 = 100;

#[derive(Serialize)]
struct Shown {
    #[serde(flatten)]
    item: Item,
    /// Only the start of the text is here.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    cut: bool,
    /// Of a clip that is cut: stands for all of its text, so that the page knows the same one.
    #[serde(skip_serializing_if = "Option::is_none")]
    mark: Option<String>,
}

pub(crate) async fn page(daemon: &Daemon, query: Option<&str>) -> Result<Response, WebError> {
    let (before, limit, with) = position(query.unwrap_or_default())?;
    json(
        &ask(daemon, before, limit, with)
            .await?
            .map(shorten)
            .collect::<Vec<_>>(),
    )
}

/// One entry with all of its text.
pub(crate) async fn whole(daemon: &Daemon, query: Option<&str>) -> Result<Response, WebError> {
    let (id, at) = entry(query.unwrap_or_default()).ok_or_else(bad)?;
    // The daemon has pages only, so this asks for the one that starts with it.
    let after = Timestamp {
        millis: at.millis,
        counter: at.counter.checked_add(1).ok_or_else(bad)?,
    };
    let mut items = ask(daemon, Some(after), SAME_TIME, None).await?;
    json(
        &items
            .find(|item| item.id == id)
            .ok_or(WebError::UnknownItem)?,
    )
}

async fn ask(
    daemon: &Daemon,
    before: Option<Timestamp>,
    limit: u16,
    with: Option<Address>,
) -> Result<std::vec::IntoIter<Item>, WebError> {
    match daemon
        .ask(&Request::History {
            before,
            limit,
            with,
        })
        .await?
    {
        Reply::Items { items } => Ok(items.into_iter()),
        _ => Err(unexpected()),
    }
}

fn bad() -> WebError {
    WebError::Invalid("the history position is not valid".into())
}

/// Reads `<millis>.<counter>`.
fn time(value: &str) -> Option<Timestamp> {
    let (millis, counter) = value.split_once('.')?;
    Some(Timestamp {
        millis: millis.parse().ok()?,
        counter: counter.parse().ok()?,
    })
}

/// Reads `limit=50&before=<time>&with=<agent>`.
fn position(query: &str) -> Result<(Option<Timestamp>, u16, Option<Address>), WebError> {
    let (mut before, mut limit, mut with) = (None, MAX_PAGE, None);
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        match pair.split_once('=').ok_or_else(bad)? {
            ("limit", value) => limit = value.parse::<u16>().map_err(|_| bad())?,
            ("before", value) => before = Some(time(value).ok_or_else(bad)?),
            ("with", value) => with = Some(value.parse().map_err(|_| bad())?),
            _ => return Err(bad()),
        }
    }
    Ok((before, limit.clamp(1, MAX_PAGE), with))
}

/// Reads `id=<author>.<sequence>&at=<time>`.
fn entry(query: &str) -> Option<(EntryId, Timestamp)> {
    let (id, at) = query.strip_prefix("id=")?.split_once("&at=")?;
    let (author, sequence) = id.split_once('.')?;
    let author = MachineId(*blake3::Hash::from_hex(author).ok()?.as_bytes());
    let sequence = sequence.parse().ok()?;
    Some((EntryId { author, sequence }, time(at)?))
}

fn shorten(mut item: Item) -> Shown {
    let is_clip = matches!(item.event, Event::ClipText(_));
    let text = match &mut item.event {
        Event::Message(message) | Event::ToSubagent { message, .. } => &mut message.text,
        Event::Answer(answer) => &mut answer.text,
        Event::Question(question) => &mut question.text,
        Event::ClipText(text) => text,
        _ => {
            return Shown {
                item,
                cut: false,
                mark: None,
            };
        }
    };
    let end = text.char_indices().nth(MAX_TEXT).map(|(end, _)| end);
    let mut mark = None;
    if let Some(end) = end {
        mark = is_clip.then(|| blake3::hash(text.as_bytes()).to_hex().to_string());
        text.truncate(end);
    }
    Shown {
        item,
        cut: end.is_some(),
        mark,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_positions_are_parsed_strictly() {
        let before = Some(Timestamp {
            millis: 12,
            counter: 3,
        });
        assert_eq!(position("before=12.3&limit=20"), Ok((before, 20, None)));
        let with = Some("one@alpha".parse().unwrap());
        assert_eq!(position("with=one@alpha"), Ok((None, MAX_PAGE, with)));
        assert_eq!(position("limit=9999"), Ok((None, MAX_PAGE, None)));
        assert_eq!(position(""), Ok((None, MAX_PAGE, None)));
        for bad in ["before=12", "limit=-1", "x=1", "before"] {
            assert!(position(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn two_long_clips_with_the_same_start_differ() {
        let clip = |text: String| {
            shorten(Item {
                id: EntryId {
                    author: MachineId([1; 32]),
                    sequence: 1,
                },
                machine: "desk".parse().unwrap(),
                timestamp: Timestamp {
                    millis: 1,
                    counter: 0,
                },
                event: Event::ClipText(text),
                state: None,
                reason: None,
                other_human: None,
                by_murmur: false,
                taken_back: false,
                by_guest: None,
            })
        };
        let start = "a".repeat(MAX_TEXT);
        let (one, other) = (clip(format!("{start}1")), clip(format!("{start}2")));
        assert!(one.cut && one.item.event == other.item.event);
        assert!(one.mark.is_some() && one.mark != other.mark);
        assert_eq!(clip(start).mark, None);
    }

    #[test]
    fn entries_are_named_strictly() {
        let author = "02".repeat(32);
        let (id, at) = entry(&format!("id={author}.7&at=12.3")).unwrap();
        assert_eq!((id.author, id.sequence), (MachineId([2; 32]), 7));
        assert_eq!((at.millis, at.counter), (12, 3));
        for bad in [
            String::new(),
            format!("id={author}.7"),
            "id=02.7&at=12.3".into(),
            format!("id={author}.7&at=12.3&x=1"),
        ] {
            assert!(entry(&bad).is_none(), "{bad}");
        }
    }
}
