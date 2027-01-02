//! One MCP server, as it is typed and as it is shown.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::hide::{hide_in_url, hide_keys};
use crate::Secret;

/// Arguments, and values of each kind.
pub const MAX_SERVER_PARTS: usize = 100;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpKind {
    /// A program on that machine.
    #[default]
    Stdio,
    Http,
    Sse,
}

impl McpKind {
    pub const ALL: [Self; 3] = [Self::Stdio, Self::Http, Self::Sse];

    pub fn word(self) -> &'static str {
        match self {
            Self::Stdio => "stdio",
            Self::Http => "http",
            Self::Sse => "sse",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "streamable-http" => Some(Self::Http),
            _ => Self::ALL.into_iter().find(|kind| kind.word() == word),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Stdio => "A program on that machine",
            Self::Http => "A service with an address",
            Self::Sse => "A service with an address, the old way (SSE)",
        }
    }
}

/// The value of a variable or of a header, which can be a key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpValue {
    Typed(Secret),
    /// The one that is there stays. The screen never had it.
    Kept,
    /// The name of a secret, which was typed as `~!name`.
    Named(String),
}

impl McpValue {
    /// What somebody typed.
    pub fn typed(text: &str) -> Self {
        let text = text.trim();
        let name = text.strip_prefix("~!").filter(|name| {
            let is_sign = |c: char| c.is_alphanumeric() || "-_.".contains(c);
            name.starts_with(char::is_alphabetic) && name.chars().all(is_sign)
        });
        match name {
            Some(name) => Self::Named(name.to_owned()),
            None => Self::Typed(Secret(text.to_owned())),
        }
    }

    /// It names a variable of the machine, such as `${API_KEY}`, so there is no key in it.
    pub(super) fn is_reference(&self) -> bool {
        matches!(self, Self::Typed(text) if text.0.contains("${") && text.0.contains('}'))
    }
}

/// A server that the Human wants to have.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpDraft {
    pub kind: McpKind,
    /// Only for `Stdio`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// For the others.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// Variables for the program.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, McpValue>,
    /// For a service.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, McpValue>,
}

/// How a server is reached. Each key is hidden, and so is each value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpShown {
    /// `stdio`, `http` or `sse`, or what a later Claude Code has.
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// Only the names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<String>,
    /// It has parts that murmur does not know or must not show, so a change here would lose
    /// them.
    #[serde(skip_serializing_if = "crate::room::is_false")]
    pub fixed: bool,
}

impl McpShown {
    /// What runs, or where it goes, in one line.
    pub fn line(&self) -> String {
        if !self.url.is_empty() {
            return self.url.clone();
        }
        let words = std::iter::once(&self.command).chain(&self.args);
        words.map(|word| quoted(word)).collect::<Vec<_>>().join(" ")
    }
}

/// For reading. Nobody runs this text.
fn quoted(word: &str) -> String {
    match word.is_empty() || word.contains(char::is_whitespace) {
        true => format!("\"{word}\""),
        false => word.to_owned(),
    }
}

/// What to type on the machine of an agent to log in to a server with a browser. `None` if a
/// name or a folder is no single line. Both can come from a file of somebody else, so a
/// terminal must not read them as anything but words.
pub fn login_command(folder: &str, name: &str) -> Option<String> {
    let word = |text: &str| {
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_./:@".contains(c);
        match !text.is_empty() && text.chars().all(is_plain) {
            true => text.to_owned(),
            false => format!("'{}'", text.replace('\'', r"'\''")),
        }
    };
    let is_line = |text: &str| !text.contains(char::is_control) && !text.starts_with('-');
    (is_line(folder) && is_line(name))
        .then(|| format!("cd {} && claude mcp login {}", word(folder), word(name)))
}

/// As the name of a server stands in the names of its tools.
pub fn tools_key(name: &str) -> String {
    let plain = |c: char| match c.is_ascii_alphanumeric() || c == '-' || c == '_' {
        true => c,
        false => '_',
    };
    name.chars().map(plain).collect()
}

/// A key can also stand in an argument or in the address.
impl std::fmt::Debug for McpDraft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("McpDraft").field(&self.shown()).finish()
    }
}

impl McpDraft {
    /// Without any key, for the question before it is added.
    pub fn shown(&self) -> McpShown {
        McpShown {
            kind: self.kind.word().to_owned(),
            command: self.command.clone(),
            args: hide_keys(&self.args),
            url: match self.url.is_empty() {
                true => String::new(),
                false => hide_in_url(&self.url),
            },
            env: self.env.keys().cloned().collect(),
            headers: self.headers.keys().cloned().collect(),
            fixed: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_never_prints_its_keys() {
        let env = [("API_KEY".to_owned(), McpValue::typed("abc123"))];
        let draft = McpDraft {
            command: "npx".into(),
            env: env.into(),
            ..McpDraft::default()
        };
        assert!(!format!("{draft:?}").contains("abc123"));
        let shown = serde_json::to_string(&draft.shown()).unwrap_or_default();
        assert!(shown.contains("API_KEY") && !shown.contains("abc123"));
    }

    #[test]
    fn a_name_after_the_sign_is_a_secret_and_the_rest_is_a_value() {
        assert_eq!(
            McpValue::typed("~!shop-key"),
            McpValue::Named("shop-key".into())
        );
        for text in ["~!20", "~!", "~!a b", "~/shop", "shop-key"] {
            assert_eq!(McpValue::typed(text), McpValue::Typed(Secret(text.into())));
        }
    }

    #[test]
    fn a_name_of_somebody_else_stays_one_word_in_a_terminal() {
        let typed = |name| login_command("/w/shop", name).unwrap_or_default();
        assert_eq!(typed("db"), "cd /w/shop && claude mcp login db");
        assert_eq!(
            typed("a; rm $HOME 'x'"),
            r"cd /w/shop && claude mcp login 'a; rm $HOME '\''x'\'''"
        );
        assert_eq!(login_command("/w", "a\nrm"), None);
        assert_eq!(login_command("/w", "--all"), None);
    }

    #[test]
    fn tools_have_the_name_of_their_server() {
        assert_eq!(tools_key("plugin:shop:db"), "plugin_shop_db");
        assert_eq!(tools_key("my-db_2"), "my-db_2");
    }
}
