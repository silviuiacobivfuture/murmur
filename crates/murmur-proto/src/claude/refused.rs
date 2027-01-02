//! Why something of Claude Code cannot be changed like that.

use murmur_core::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeRefused {
    /// The PIN is not enough for it.
    Password,
    /// The name of a server.
    Name,
    /// With the part that is wrong.
    Server(&'static str),
    Pasted(&'static str),
    KeyInProject,
    /// A secret by its name, which cannot be read here.
    Secret(String),
    /// There is no such server, plugin or rule.
    Missing(String),
    Exists(String),
    /// A plugin or an organization brought it, or it has parts that murmur does not know.
    NotYours(String),
    /// murmur's own plugin.
    Murmurs,
    Plugin,
    Market,
    Rule,
    /// A file of Claude Code that murmur cannot read, so it does not write it either.
    Unreadable(String),
    /// With the reason of the system.
    Unwritable(String, String),
    /// Somebody changed it since it was read.
    Outdated(String),
    TooLarge(String),
    /// This Claude Code cannot take a server without showing its keys. With its version, or
    /// nothing if it is not known.
    Old(String),
    /// The daemon was started from inside a Claude, where Claude Code takes no server.
    Inside,
    /// The old server is gone, and the new one is not there either.
    Lost(String),
    /// What Claude Code said, without keys.
    Failed(String),
}

impl Diagnostic for ClaudeRefused {
    fn code(&self) -> &'static str {
        match self {
            Self::Name => "parts.name",
            Self::Password => "parts.password",
            Self::Server(_) => "parts.server",
            Self::Pasted(_) => "parts.pasted",
            Self::KeyInProject => "parts.key_in_project",
            Self::Secret(_) => "parts.secret",
            Self::Missing(_) => "parts.missing",
            Self::Exists(_) => "parts.exists",
            Self::NotYours(_) => "parts.not_yours",
            Self::Murmurs => "parts.murmurs",
            Self::Plugin => "parts.plugin",
            Self::Market => "parts.market",
            Self::Rule => "parts.rule",
            Self::Unreadable(_) => "parts.unreadable",
            Self::Unwritable(..) => "parts.unwritable",
            Self::Outdated(_) => "parts.outdated",
            Self::TooLarge(_) => "parts.too_large",
            Self::Old(_) => "parts.old",
            Self::Inside => "parts.inside",
            Self::Lost(_) => "parts.lost",
            Self::Failed(_) => "parts.failed",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Server(why) | Self::Pasted(why) => return (*why).to_owned(),
            Self::Unwritable(_, why) => return why.clone(),
            Self::Failed(why) if !why.is_empty() => return why.clone(),
            Self::Name => {
                "a name has up to 64 letters, digits, - and _. Claude Code keeps some names for \
                 itself"
            }
            Self::Password => {
                "something new can run on that machine after it, so the PIN is not enough"
            }
            Self::KeyInProject => "others get the files of a project, and a key with them",
            Self::Secret(_) => "this version of murmur has no store for secrets",
            Self::Missing(_) => "somebody took it away meanwhile, or the name is another one",
            Self::Exists(_) => "two with one name cannot be at one place",
            Self::NotYours(_) => {
                "a plugin, your account or your organization brought it, or it has parts that \
                 murmur does not know"
            }
            Self::Murmurs => "without it this agent is not in murmur any more",
            Self::Plugin => "a plugin is named with its marketplace, such as tools@shop",
            Self::Market => "a marketplace is owner/name of GitHub, or an address with https://",
            Self::Rule => "a rule is the name of a tool, with a part in brackets or without",
            Self::Unreadable(_) => "it is no JSON that murmur can read, so a change could break it",
            Self::Outdated(_) => "somebody changed it since you opened it",
            Self::TooLarge(_) => "there is a limit of 256 kilobytes",
            Self::Old(_) => {
                "murmur gives the keys of a server to Claude Code so that no other program sees \
                 them. Claude Code can do that from 2.1.327 on"
            }
            Self::Inside => {
                "murmur was started there from inside a Claude. Claude Code takes no server in a \
                 session, because its own question would not show it"
            }
            Self::Lost(_) => "Claude Code refused the new one, and then the old one too",
            Self::Failed(_) => "Claude Code gave no reason",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Password => "enter the murmur password as well",
            Self::Name => "choose another name, such as shop-db",
            Self::Server(_) => "correct it, then try again",
            Self::Pasted(_) => {
                "paste one `claude mcp add` line or the JSON of one server, or fill in the form"
            }
            Self::KeyInProject => {
                "choose \"This folder\" or \"All folders\", or write ${NAME} for a variable of that \
                 machine"
            }
            Self::Secret(_) => "type the key itself. murmur never shows it again",
            Self::Missing(_) => "look at the list again",
            Self::Exists(_) => "change the one that is there, or choose another name",
            Self::NotYours(_) => "turn it off here, or change it where it comes from",
            Self::Murmurs => "remove the agent from its room, if you do not want it there",
            Self::Plugin => "write it as NAME@MARKETPLACE",
            Self::Market => "correct the address, then try again",
            Self::Rule => "write it such as Bash(npm test:*) or WebFetch",
            Self::Unreadable(_) => "open the file on that machine and correct it",
            Self::Unwritable(..) => "correct who can write to this file on that machine",
            Self::Outdated(_) => "open it again, and put your change into it",
            Self::TooLarge(_) => "make it shorter",
            Self::Old(_) => "run `claude update` on that machine, then try again",
            Self::Inside => {
                "run `murmur service restart` on that machine, in a terminal outside of Claude Code. \
                 Then try again"
            }
            Self::Lost(_) => "add the server again, with its keys",
            Self::Failed(_) => "correct what it says, then try again",
        }
        .into()
    }
}

impl std::fmt::Display for ClaudeRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Password => f.write_str("this change needs your murmur password"),
            Self::Name => f.write_str("a server cannot have this name"),
            Self::Server(_) => f.write_str("Claude Code could not use this server"),
            Self::Pasted(_) => f.write_str("murmur cannot read this as one MCP server"),
            Self::KeyInProject => f.write_str("a key cannot be in a file of the project"),
            Self::Secret(name) => write!(f, "murmur cannot read the secret ~!{name}"),
            Self::Missing(name) => write!(f, "there is no {name} here"),
            Self::Exists(name) => write!(f, "there is a server {name} already"),
            Self::NotYours(name) => write!(f, "murmur cannot change {name}"),
            Self::Murmurs => f.write_str("murmur does not turn off its own plugin"),
            Self::Plugin => f.write_str("this is not the name of a plugin"),
            Self::Market => f.write_str("this is not a marketplace"),
            Self::Rule => f.write_str("Claude Code could not use this rule"),
            Self::Unreadable(file) => write!(f, "murmur cannot read {file}"),
            Self::Unwritable(file, _) => write!(f, "murmur cannot write {file}"),
            Self::Outdated(file) => write!(f, "{file} is another one now"),
            Self::TooLarge(file) => write!(f, "{file} is too large"),
            Self::Old(version) if version.is_empty() => {
                f.write_str("murmur cannot read the version of Claude Code on that machine")
            }
            Self::Old(version) => write!(f, "Claude Code {version} is too old for this"),
            Self::Inside => f.write_str("Claude Code takes no server from murmur there now"),
            Self::Lost(name) => write!(f, "the server {name} is removed, and not saved again"),
            Self::Failed(_) => f.write_str("Claude Code did not make the change"),
        }
    }
}

impl std::error::Error for ClaudeRefused {}
