//! What counts as a command in the chat of an agent, the same for every screen.

/// What the Human typed into the chat of an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed<'a> {
    /// A message. A space before a slash makes it one.
    Text,
    Command {
        name: &'a str,
        words: &'a str,
    },
}

/// `/name words` is a command. A path, such as `/etc/hosts`, is none.
pub fn typed(text: &str) -> Typed<'_> {
    let Some(rest) = text.strip_prefix('/') else {
        return Typed::Text;
    };
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let (name, words) = rest.split_at(end);
    let is_name = |c: char| c.is_alphanumeric() || "-_:.".contains(c);
    let starts = name.starts_with(char::is_alphanumeric);
    match starts && name.chars().all(is_name) {
        true => Typed::Command {
            name,
            words: words.trim(),
        },
        false => Typed::Text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_slash_with_a_name_is_a_command() {
        let command = |name, words| Typed::Command { name, words };
        for (text, wanted) in [
            ("/compact", command("compact", "")),
            (
                "/compact  keep the API\n",
                command("compact", "keep the API"),
            ),
            ("/murmur:messaging x", command("murmur:messaging", "x")),
            ("/mcp__shop__order 7", command("mcp__shop__order", "7")),
            (" /compact", Typed::Text),
            ("/etc/hosts is wrong", Typed::Text),
            ("/", Typed::Text),
            ("/ x", Typed::Text),
            ("/--help", Typed::Text),
            ("say /compact", Typed::Text),
        ] {
            assert_eq!(typed(text), wanted, "{text:?}");
        }
    }
}
