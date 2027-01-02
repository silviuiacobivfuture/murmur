//! What people find in the guide of an MCP server and paste: a line with `claude mcp add`, or
//! a piece of JSON. Nothing of it runs. It only fills in the form.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::{ClaudeRefused, ClaudeScope, McpDraft, McpKind, McpValue};

/// More is no description of one server.
const MAX_PASTE: usize = 64 * 1024;

type Found = (String, Option<ClaudeScope>, McpDraft);

fn wrong(why: &'static str) -> ClaudeRefused {
    ClaudeRefused::Pasted(why)
}

/// Returns the name, which can be empty, where it is to count if that was said, and the server.
pub fn read_server(text: &str) -> Result<Found, ClaudeRefused> {
    let text = text.trim();
    if text.len() > MAX_PASTE {
        return Err(wrong("it is too long"));
    }
    match text.starts_with(['{', '"']) {
        true => read_json(text).map(|(name, draft)| (name, None, draft)),
        false => read_line(text),
    }
}

fn read_json(text: &str) -> Result<(String, McpDraft), ClaudeRefused> {
    // Guides often show only the lines of the one server.
    let whole = serde_json::from_str::<Value>(text)
        .or_else(|_| serde_json::from_str(&format!("{{{}}}", text.trim_end_matches(','))));
    let whole = whole.map_err(|_| wrong("it is no complete JSON"))?;
    let object = whole.as_object().ok_or(wrong("it is no server"))?;
    let servers = ["mcpServers", "servers"];
    let servers = servers.iter().find_map(|key| object.get(*key)?.as_object());
    if let Some(servers) = servers {
        return only(servers);
    }
    match object.contains_key("command") || object.contains_key("url") {
        true => Ok((String::new(), McpDraft::from_json(object)?)),
        false => only(object),
    }
}

fn only(servers: &Map<String, Value>) -> Result<(String, McpDraft), ClaudeRefused> {
    let mut all = servers.iter();
    match (all.next(), all.next()) {
        (Some((name, server)), None) => {
            let server = server.as_object().ok_or(wrong("it is no server"))?;
            Ok((name.clone(), McpDraft::from_json(server)?))
        }
        (None, _) => Err(wrong("there is no server in it")),
        _ => Err(wrong("there is more than one server in it. Paste one")),
    }
}

impl McpDraft {
    /// One server as the files of Claude Code have it.
    pub fn from_json(server: &Map<String, Value>) -> Result<Self, ClaudeRefused> {
        let text = |key: &str| {
            let text = server.get(key).and_then(Value::as_str);
            text.unwrap_or_default().to_owned()
        };
        let values = |key: &str| {
            let all = server.get(key).and_then(Value::as_object);
            let all = all.into_iter().flatten().map(|(name, value)| {
                let value = match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                (name.clone(), McpValue::typed(&value))
            });
            all.collect::<BTreeMap<_, _>>()
        };
        let kind = match text("type").as_str() {
            "" if server.contains_key("url") => McpKind::Http,
            "" => McpKind::Stdio,
            word => {
                McpKind::from_word(word).ok_or(wrong("murmur does not know this kind of server"))?
            }
        };
        let args = server.get("args").and_then(Value::as_array);
        let args = args.into_iter().flatten().filter_map(Value::as_str);
        Ok(Self {
            kind,
            command: text("command"),
            args: args.map(Into::into).collect(),
            url: text("url"),
            env: values("env"),
            headers: values("headers"),
        })
    }
}

fn read_line(text: &str) -> Result<Found, ClaudeRefused> {
    // A line that goes on with a backslash.
    let text = text.replace("\\\r\n", " ").replace("\\\n", " ");
    let text = text.trim().trim_start_matches("$ ");
    if text.contains('\n') {
        return Err(wrong("there is more than one line in it"));
    }
    let words = split(text).ok_or(wrong("a quotation mark is open"))?;
    let rest = match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["claude", "mcp", "add", ..] => &words[3..],
        ["claude", "mcp", "add-json", ..] => return add_json(&words[3..]),
        [] => return Err(wrong("it is empty")),
        // Only the command of the server.
        [first, ..] if !first.starts_with('-') && first != "claude" => {
            let draft = match first.contains("://") {
                true => McpDraft {
                    kind: McpKind::Http,
                    url: words[0].clone(),
                    ..McpDraft::default()
                },
                false => McpDraft {
                    command: words[0].clone(),
                    args: words[1..].to_vec(),
                    ..McpDraft::default()
                },
            };
            return Ok((String::new(), None, draft));
        }
        _ => return Err(wrong("it is no `claude mcp add`")),
    };
    add(rest)
}

fn scope_of(word: &str) -> Result<ClaudeScope, ClaudeRefused> {
    let scope = ClaudeScope::from_flag(word);
    let known = Some(scope).filter(|scope| scope.flag().is_some());
    known.ok_or(wrong("its scope is not local, project or user"))
}

fn add_json(words: &[String]) -> Result<Found, ClaudeRefused> {
    let (mut plain, mut scope) = (Vec::new(), None);
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "-s" | "--scope" => scope = Some(scope_of(words.next().map_or("", |one| one))?),
            _ => plain.push(word),
        }
    }
    let [name, json] = plain[..] else {
        return Err(wrong("there is no name or no JSON in it"));
    };
    Ok((name.clone(), scope, read_json(json)?.1))
}

fn add(words: &[String]) -> Result<Found, ClaudeRefused> {
    let mut draft = McpDraft::default();
    let (mut kind, mut scope, mut plain) = (None, None, Vec::new());
    let mut at = 0;
    while let Some(word) = words.get(at) {
        at += 1;
        // All after this belongs to the program.
        if word == "--" {
            plain.extend(words[at..].iter().cloned());
            break;
        }
        // The options end where a program begins, and not after an address.
        let is_program = plain.len() >= 2 && !plain[1].contains("://");
        if is_program || !word.starts_with('-') {
            plain.push(word.clone());
            continue;
        }
        let (flag, joined) = match word.split_once('=').filter(|_| word.starts_with("--")) {
            Some((flag, value)) => (flag, Some(value.to_owned())),
            None => (word.as_str(), None),
        };
        let value = joined.or_else(|| {
            at += 1;
            words.get(at - 1).cloned()
        });
        let value = value.ok_or(wrong("an option has no value"))?;
        match flag {
            "-s" | "--scope" => scope = Some(scope_of(&value)?),
            "-t" | "--transport" => {
                let known = McpKind::from_word(&value);
                kind = Some(known.ok_or(wrong("murmur does not know this kind of server"))?);
            }
            "-e" | "--env" => {
                let (name, value) = value
                    .split_once('=')
                    .ok_or(wrong("a variable has no value"))?;
                draft.env.insert(name.to_owned(), McpValue::typed(value));
                // Claude Code takes several after one option.
                while let Some((name, value)) = words.get(at).and_then(|word| variable(word)) {
                    draft.env.insert(name.to_owned(), McpValue::typed(value));
                    at += 1;
                }
            }
            "-H" | "--header" => {
                let (name, value) = value
                    .split_once(':')
                    .ok_or(wrong("a header has no value"))?;
                let name = name.trim().to_owned();
                draft.headers.insert(name, McpValue::typed(value));
            }
            _ => return Err(wrong("it has an option that murmur does not know")),
        }
    }
    let mut plain = plain.into_iter();
    let name = plain.next().ok_or(wrong("there is no name in it"))?;
    let target = plain
        .next()
        .ok_or(wrong("there is no command or address in it"))?;
    let is_url = target.starts_with("https://") || target.starts_with("http://");
    draft.kind = kind.unwrap_or(match is_url {
        true => McpKind::Http,
        false => McpKind::Stdio,
    });
    match draft.kind {
        McpKind::Stdio => (draft.command, draft.args) = (target, plain.collect()),
        McpKind::Http | McpKind::Sse => {
            if plain.next().is_some() {
                return Err(wrong("there is more after the address"));
            }
            draft.url = target;
        }
    }
    Ok((name, scope, draft))
}

/// `NAME=value` with the name in capital letters.
fn variable(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    let is_sign = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
    (!name.is_empty() && name.chars().all(is_sign)).then_some((name, value))
}

/// As a shell splits a line, without anything else that a shell does. `None` if a quotation
/// mark is open.
fn split(text: &str) -> Option<Vec<String>> {
    let (mut words, mut word, mut is_word) = (Vec::new(), String::new(), false);
    let mut open = None;
    let mut signs = text.chars();
    while let Some(sign) = signs.next() {
        match (open, sign) {
            (Some(mark), sign) if sign == mark => open = None,
            (Some('"') | None, '\\') => word.extend(signs.next()),
            (Some(_), sign) => word.push(sign),
            (None, '"' | '\'') => (open, is_word) = (Some(sign), true),
            (None, sign) if sign.is_whitespace() => {
                if std::mem::take(&mut is_word) || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            (None, sign) => word.push(sign),
        }
    }
    if is_word || !word.is_empty() {
        words.push(word);
    }
    open.is_none().then_some(words)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn values(all: &[(&str, &str)]) -> BTreeMap<String, McpValue> {
        let pair = |(name, value): &(&str, &str)| ((*name).into(), McpValue::typed(value));
        all.iter().map(pair).collect()
    }

    #[test]
    fn a_line_of_a_guide_fills_in_the_form() {
        let line =
            "claude mcp add shop -s user -e API_KEY=abc -e MODE=fast -- npx -y shop-mcp --all";
        let (name, scope, draft) = read_server(line).unwrap();
        assert_eq!((name.as_str(), scope), ("shop", Some(ClaudeScope::All)));
        assert_eq!(draft.command, "npx");
        assert_eq!(draft.args, ["-y", "shop-mcp", "--all"]);
        assert_eq!(draft.env, values(&[("API_KEY", "abc"), ("MODE", "fast")]));

        let line = "$ claude mcp add --transport http shop https://shop.example/mcp \\\n  \
                    --header \"Authorization: Bearer abc\"";
        // Most guides have the key after the address.
        let (.., draft) = read_server(line).unwrap();
        assert_eq!(draft.headers, values(&[("Authorization", "Bearer abc")]));
        let line = "claude mcp add --transport=http --header 'X-Api-Key: abc' shop https://shop.example/mcp";
        let (name, scope, draft) = read_server(line).unwrap();
        assert_eq!(
            (name.as_str(), scope, draft.kind),
            ("shop", None, McpKind::Http)
        );
        assert_eq!(draft.url, "https://shop.example/mcp");
        assert_eq!(draft.headers, values(&[("X-Api-Key", "abc")]));
    }

    #[test]
    fn json_of_a_guide_fills_it_in_too() {
        let server =
            r#"{"command":"npx","args":["-y","shop-mcp"],"env":{"API_KEY":"abc","PORT":80}}"#;
        let wanted = McpDraft {
            command: "npx".into(),
            args: vec!["-y".into(), "shop-mcp".into()],
            env: values(&[("API_KEY", "abc"), ("PORT", "80")]),
            ..McpDraft::default()
        };
        for (text, name) in [
            (server.to_owned(), ""),
            (format!(r#"{{"mcpServers":{{"shop":{server}}}}}"#), "shop"),
            (format!(r#"{{"shop":{server}}}"#), "shop"),
            (format!(r#""shop":{server},"#), "shop"),
            (format!("claude mcp add-json shop '{server}'"), "shop"),
        ] {
            let (found, _, draft) = read_server(&text).unwrap();
            assert_eq!((found.as_str(), &draft), (name, &wanted), "{text}");
        }
        let (.., draft) = read_server(r#"{"url":"https://shop.example/mcp"}"#).unwrap();
        assert_eq!(draft.kind, McpKind::Http);
    }

    #[test]
    fn what_is_no_server_says_why() {
        for text in [
            "",
            "{",
            "{}",
            r#"{"a":{"command":"x"},"b":{"command":"y"}}"#,
            r#"{"type":"carrier-pigeon","url":"https://shop.example"}"#,
            "claude mcp add shop",
            "claude mcp remove shop",
            "claude mcp add shop --danger x npx",
            "claude mcp add shop https://shop.example/mcp more",
            "claude mcp add 'shop npx",
            "npx a\nrm -r b",
        ] {
            assert!(read_server(text).is_err(), "{text}");
        }
    }
}
