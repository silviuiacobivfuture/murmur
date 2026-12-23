//! `--json` output: the protocol's own names and fields, with binary IDs
//! written as text.

use std::fmt::Write;

use serde::Serialize;
use serde_json::Value;

use crate::{CliError, text::is_unsafe};

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing to a string cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

pub fn render(value: &impl Serialize, pretty: bool) -> Result<String, CliError> {
    let value = tidy(serde_json::to_value(value).map_err(|_| CliError::UnexpectedReply)?);
    let text = if pretty {
        serde_json::to_string_pretty(&value)
    } else {
        serde_json::to_string(&value)
    }
    .map_err(|_| CliError::UnexpectedReply)?;
    // JSON may hold these unescaped, but a terminal would act on them.
    Ok(text
        .chars()
        .fold(String::with_capacity(text.len()), |mut safe, c| {
            if c != '\n' && is_unsafe(c) {
                let mut units = [0; 2];
                for unit in c.encode_utf16(&mut units) {
                    let _ = write!(safe, "\\u{unit:04x}");
                }
            } else {
                safe.push(c);
            }
            safe
        }))
}

fn tidy(value: Value) -> Value {
    match value {
        Value::Array(items) => match binary(&items) {
            Some(bytes) => Value::String(hex(&bytes)),
            None => Value::Array(items.into_iter().map(tidy).collect()),
        },
        Value::Object(fields) => {
            let fields: serde_json::Map<_, _> =
                fields.into_iter().map(|(k, v)| (k, tidy(v))).collect();
            if fields.len() == 2
                && let (Some(Value::String(author)), Some(Value::Number(sequence))) =
                    (fields.get("author"), fields.get("sequence"))
            {
                return Value::String(format!("{author}-{sequence}"));
            }
            Value::Object(fields)
        }
        other => other,
    }
}

/// Session IDs have 16 bytes; machine IDs and hashes have 32. The protocol has
/// no other lists of numbers.
fn binary(items: &[Value]) -> Option<Vec<u8>> {
    if !matches!(items.len(), 16 | 32) {
        return None;
    }
    items
        .iter()
        .map(|item| item.as_u64().and_then(|n| u8::try_from(n).ok()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::MachineId;
    use murmur_proto::{Delivery, EntryId, Event};

    #[test]
    fn ids_are_text_and_control_characters_are_escaped() {
        let event = Event::Progress {
            message: EntryId {
                author: MachineId([0xab; 32]),
                sequence: 7,
            },
            state: Delivery::Delivered,
        };
        let json = render(&event, false).unwrap();
        assert!(
            json.contains(&format!("\"{}-7\"", "ab".repeat(32))),
            "{json}"
        );

        let text = "a\u{9b}b\u{202e}\u{e0041}\x1b";
        let json = render(&Event::ClipText(text.into()), false).unwrap();
        assert!(!json.chars().any(is_unsafe), "{json}");
        let back: Event = serde_json::from_str(&json).unwrap();
        assert_eq!(back, Event::ClipText(text.into()));
    }
}
