//! What Claude Code could not use is refused before anything is changed.

use super::{
    ClaudeChange, ClaudeRefused, ClaudeScope, MAX_MEMORY, MAX_SERVER_PARTS, McpDraft, McpKind,
    McpValue, is_murmurs,
};

const MAX_NAME: usize = 64;
const MAX_TEXT: usize = 8 * 1024;
/// Of a rule, and of the name of a plugin.
const MAX_WORDS: usize = 500;
/// Claude Code keeps them for itself.
const TAKEN: [&str; 3] = ["workspace", "claude-in-chrome", "computer-use"];

impl ClaudeChange {
    /// Before anything happens. What comes here reaches a command line of Claude Code.
    pub fn check(&self) -> Result<(), ClaudeRefused> {
        match self {
            Self::PutServer {
                name,
                scope,
                server,
                ..
            } => server.check(name, *scope),
            Self::RemoveServer { name, scope } => {
                check_name(name)?;
                known_scope(*scope, name)
            }
            // Those of plugins and of an account have other signs in their names.
            Self::TurnServer { name, .. } | Self::ReconnectServer { name } => {
                match !is_word(name) || name == "all" {
                    true => Err(ClaudeRefused::Name),
                    false => Ok(()),
                }
            }
            Self::InstallPlugin { plugin, scope }
            | Self::TurnPlugin { plugin, scope, .. }
            | Self::RemovePlugin { plugin, scope } => {
                check_plugin(plugin)?;
                known_scope(*scope, plugin)?;
                let goes = !matches!(
                    self,
                    Self::InstallPlugin { .. } | Self::TurnPlugin { on: true, .. }
                );
                match goes && is_murmurs(plugin) {
                    true => Err(ClaudeRefused::Murmurs),
                    false => Ok(()),
                }
            }
            Self::AddMarket { source } => check_market(source),
            Self::RemoveMarket { name } => match name.as_str() {
                "murmur" => Err(ClaudeRefused::Murmurs),
                name if is_plain(name) => Ok(()),
                _ => Err(ClaudeRefused::Market),
            },
            Self::AddRule { rule, scope, .. } | Self::RemoveRule { rule, scope, .. } => {
                known_scope(*scope, rule)?;
                check_rule(rule)
            }
            Self::PutMemory { file, text, .. } => match text.0.len() > MAX_MEMORY {
                true => Err(ClaudeRefused::TooLarge(file.title().into())),
                false => Ok(()),
            },
        }
    }
}

fn known_scope(scope: ClaudeScope, name: &str) -> Result<(), ClaudeRefused> {
    let known = scope.flag().map(|_| ());
    known.ok_or_else(|| ClaudeRefused::NotYours(name.to_owned()))
}

/// One line that is no option.
fn is_word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_WORDS
        && !text.starts_with('-')
        && text.trim() == text
        && !text.contains(char::is_control)
}

fn is_plain(text: &str) -> bool {
    let is_sign = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    is_word(text) && text.chars().all(is_sign)
}

fn check_plugin(plugin: &str) -> Result<(), ClaudeRefused> {
    let (name, market) = plugin.split_once('@').ok_or(ClaudeRefused::Plugin)?;
    let is_good = is_plain(name) && is_plain(market);
    is_good.then_some(()).ok_or(ClaudeRefused::Plugin)
}

fn check_market(source: &str) -> Result<(), ClaudeRefused> {
    let is_url = source.starts_with("https://") && !source.contains(char::is_whitespace);
    let short = source.split_once('/');
    // A folder of that machine, such as `../x`, is no market.
    let is_short = short.is_some_and(|(owner, name)| {
        let is_folder = owner.starts_with('.') || [".", ".."].contains(&name);
        is_plain(owner) && is_plain(name) && !is_folder
    });
    let is_good = is_word(source) && (is_url || is_short);
    is_good.then_some(()).ok_or(ClaudeRefused::Market)
}

fn check_rule(rule: &str) -> Result<(), ClaudeRefused> {
    let (tool, rest) = rule
        .split_once('(')
        .map_or((rule, None), |(tool, rest)| (tool, Some(rest)));
    let is_sign = |c: char| c.is_ascii_alphanumeric() || "-_*".contains(c);
    let is_good = is_word(rule)
        && !tool.is_empty()
        && tool.chars().all(is_sign)
        && rest.is_none_or(|rest| rest.len() > 1 && rest.ends_with(')'));
    is_good.then_some(()).ok_or(ClaudeRefused::Rule)
}

fn is_line(text: &str) -> bool {
    text.len() <= MAX_TEXT && !text.contains(char::is_control)
}

impl McpDraft {
    /// Why Claude Code could not use it, before anything is changed.
    pub fn check(&self, name: &str, scope: ClaudeScope) -> Result<(), ClaudeRefused> {
        check_name(name)?;
        if scope.flag().is_none() {
            return Err(ClaudeRefused::NotYours(name.to_owned()));
        }
        let wrong = |why: &'static str| Err(ClaudeRefused::Server(why));
        let count = self.args.len().max(self.env.len()).max(self.headers.len());
        if count > MAX_SERVER_PARTS {
            return wrong("it has more than 100 arguments or values");
        }
        match self.kind {
            McpKind::Stdio => {
                if self.command.trim().is_empty() {
                    return wrong("there is no command");
                }
                if !self.url.is_empty() || !self.headers.is_empty() {
                    return wrong("a program has no address and no headers");
                }
            }
            McpKind::Http | McpKind::Sse => {
                let rest = ["https://", "http://"];
                let rest = rest.iter().find_map(|start| self.url.strip_prefix(start));
                if rest.is_none_or(|rest| rest.is_empty() || rest.starts_with('/')) {
                    return wrong("the address does not begin with https:// or http://");
                }
                if self.url.contains(char::is_whitespace) {
                    return wrong("there is a space in the address");
                }
                if !self.command.is_empty() || !self.args.is_empty() || !self.env.is_empty() {
                    return wrong("a service has no command and no variables");
                }
            }
        }
        let texts = [&self.command, &self.url].into_iter().chain(&self.args);
        if !texts.into_iter().all(|text| is_line(text)) {
            return wrong("a part of it is too long, or has more than one line");
        }
        let is_variable = |name: &String| {
            let is_sign = |c: char| c.is_ascii_alphanumeric() || c == '_';
            !name.starts_with(|c: char| c.is_ascii_digit())
                && !name.is_empty()
                && name.chars().all(is_sign)
        };
        if !self.env.keys().all(is_variable) {
            return wrong("the name of a variable has only letters, digits and _");
        }
        let is_header = |name: &String| {
            let is_sign = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
            !name.is_empty() && name.chars().all(is_sign)
        };
        if !self.headers.keys().all(is_header) {
            return wrong("the name of a header has only letters, digits, - and _");
        }
        for value in self.env.values().chain(self.headers.values()) {
            match value {
                McpValue::Typed(text) if !is_line(&text.0) => {
                    return wrong("a value is too long, or has more than one line");
                }
                McpValue::Typed(_) | McpValue::Named(_)
                    if scope == ClaudeScope::Project && !value.is_reference() =>
                {
                    return Err(ClaudeRefused::KeyInProject);
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// For a new one. Claude Code takes the same.
fn check_name(name: &str) -> Result<(), ClaudeRefused> {
    let is_sign = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
    let is_good = !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with('-')
        && name.chars().all(is_sign)
        && !TAKEN.contains(&name);
    is_good.then_some(()).ok_or(ClaudeRefused::Name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuleKind;

    const ALL: ClaudeScope = ClaudeScope::All;

    fn rule(kind: RuleKind, rule: &str) -> ClaudeChange {
        let rule = rule.to_owned();
        ClaudeChange::AddRule {
            kind,
            rule,
            scope: ALL,
        }
    }

    /// Each of these becomes an argument of `claude`.
    #[test]
    fn nothing_that_is_typed_becomes_an_option() {
        for plugin in [
            "--all",
            "-y@shop",
            "tools",
            "a b@shop",
            "tools@--x",
            "@shop",
            "a@b@c",
        ] {
            let change = ClaudeChange::InstallPlugin {
                plugin: plugin.into(),
                scope: ALL,
            };
            assert_eq!(change.check(), Err(ClaudeRefused::Plugin), "{plugin}");
        }
        for source in [
            "--scope",
            "http://shop.example",
            "a/b/c",
            "https://a b",
            "../x",
            "./x",
            "shop/..",
            "",
        ] {
            let source = source.to_owned();
            let change = ClaudeChange::AddMarket { source };
            assert_eq!(change.check(), Err(ClaudeRefused::Market), "{change:?}");
        }
        for name in ["", "--help", "a\nb", "all", " x"] {
            let on = true;
            let name = name.to_owned();
            assert!(ClaudeChange::TurnServer { name, on }.check().is_err());
        }
    }

    #[test]
    fn a_rule_names_a_tool() {
        for good in [
            "Bash",
            "Bash(npm test:*)",
            "mcp__shop__*",
            "Read(~/.ssh/**)",
        ] {
            assert_eq!(rule(RuleKind::Deny, good).check(), Ok(()), "{good}");
        }
        for bad in ["", "()", "Bash(", "Bash()", "Bash(x", "a b", "Bash\n"] {
            assert!(rule(RuleKind::Deny, bad).check().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn murmur_does_not_turn_itself_off() {
        let plugin = "murmur@murmur".to_owned();
        let scope = ALL;
        let off = ClaudeChange::TurnPlugin {
            plugin: plugin.clone(),
            scope,
            on: false,
        };
        assert_eq!(off.check(), Err(ClaudeRefused::Murmurs));
        let gone = ClaudeChange::RemovePlugin { plugin, scope };
        assert_eq!(gone.check(), Err(ClaudeRefused::Murmurs));
    }

    #[test]
    fn what_claude_code_cannot_use_is_refused_before() {
        let stdio = || McpDraft {
            command: "npx".into(),
            ..McpDraft::default()
        };
        let http = |url: &str| McpDraft {
            kind: McpKind::Http,
            url: url.into(),
            ..McpDraft::default()
        };
        let all = ClaudeScope::All;
        assert_eq!(stdio().check("shop", all), Ok(()));
        assert_eq!(http("https://shop.example/mcp").check("shop", all), Ok(()));
        for name in ["", "--scope", "a b", "computer-use", "a/b", "ä"] {
            assert_eq!(stdio().check(name, all), Err(ClaudeRefused::Name), "{name}");
        }
        for url in ["", "shop.example", "file:///etc", "https://", "https://a b"] {
            assert!(http(url).check("shop", all).is_err(), "{url}");
        }
        assert!(McpDraft::default().check("shop", all).is_err());
        assert!(stdio().check("shop", ClaudeScope::Other).is_err());
        let two = McpDraft {
            args: vec!["a\nb".into()],
            ..stdio()
        };
        assert!(two.check("shop", all).is_err());
    }

    /// Others get the file of a project, often for good.
    #[test]
    fn a_key_never_goes_into_a_file_of_the_project() {
        let with = |value: &str| McpDraft {
            command: "npx".into(),
            env: [("API_KEY".to_owned(), McpValue::typed(value))].into(),
            ..McpDraft::default()
        };
        let project = ClaudeScope::Project;
        for value in ["abc", "~!shop-key"] {
            let refused = with(value).check("shop", project);
            assert_eq!(refused, Err(ClaudeRefused::KeyInProject));
        }
        assert_eq!(with("${API_KEY}").check("shop", project), Ok(()));
        assert_eq!(with("abc").check("shop", ClaudeScope::Folder), Ok(()));
    }
}
