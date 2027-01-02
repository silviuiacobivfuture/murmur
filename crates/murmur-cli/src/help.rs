//! `murmur --help`: commands in groups, and the exit codes.

use clap::{
    Command,
    builder::styling::{AnsiColor, Style, Styles},
    error::{ContextKind, ContextValue, ErrorKind},
};

use crate::{
    CliError,
    meant::closest,
    text::{clean, wrap},
};

const GROUPS: [(&str, &[&str]); 5] = [
    (
        "Start here",
        &[
            "setup", "login", "logout", "password", "join", "accept", "docs", "fix", "doctor",
            "explain",
        ],
    ),
    (
        "See what is happening",
        &[
            "ui",
            "status",
            "concepts",
            "watch",
            "agents",
            "lead",
            "tasks",
            "inbox",
            "history",
            "used",
            "transfers",
            "logs",
            "reach",
            "why",
        ],
    ),
    (
        "Send and share",
        &[
            "send",
            "messages",
            "tell",
            "person",
            "around",
            "copy",
            "paste",
            "clip",
            "files",
            "approvals",
            "questions",
            "requests",
        ],
    ),
    (
        "Manage",
        &[
            "room",
            "context",
            "defaults",
            "policy",
            "limit",
            "router",
            "plane",
            "machines",
            "ssh",
            "net",
            "invite",
            "humans",
            "web",
            "pin",
            "sounds",
            "notifications",
            "config",
            "hotkeys",
            "leave",
        ],
    ),
    (
        "murmur itself",
        &[
            "backup",
            "restore",
            "storage",
            "service",
            "update",
            "plugin",
            "claude",
            "version",
            "uninstall",
        ],
    ),
];

const EXIT_CODES: &str = "  0    Done
  1    It failed, a message was rejected, or doctor found a problem
  2    The command line is wrong or incomplete
  3    The murmur daemon cannot be reached
  4    Nothing was changed because you answered no
  130  Interrupted with Ctrl+C";

/// What people type for something that is part of `murmur room`. Teams were a command
/// until 0.4, and rooms were called sessions.
fn in_room(typed: &str) -> Option<&'static str> {
    match typed {
        "teams" => Some("room"),
        "rooms" | "sessions" => Some("room list"),
        _ => None,
    }
}

/// How keys of Plane begin.
pub const PLANE_KEY: &str = "plane_api_";

const TITLE: Style = AnsiColor::Cyan.on_default().bold();
const COMMAND: Style = AnsiColor::Cyan.on_default();

/// clap takes the codes out again where colour is not wanted.
fn styled(style: Style, text: &str) -> String {
    format!("{style}{text}{style:#}")
}

/// Commands without a group, such as those the binary adds, are listed last.
pub fn grouped(command: Command) -> Command {
    let mut text = String::new();
    let mut section = |title: &str, commands: Vec<&Command>| {
        if commands.is_empty() {
            return;
        }
        text += &format!("{}\n", styled(TITLE, title));
        for item in commands {
            let about = item.get_about().map(ToString::to_string);
            let name = styled(COMMAND, &format!("{:<10}", item.get_name()));
            text += &format!("  {name} {}\n", about.unwrap_or_default());
        }
        text.push('\n');
    };
    let visible = || command.get_subcommands().filter(|c| !c.is_hide_set());
    for (title, names) in GROUPS {
        let find = |name: &&str| visible().find(|command| command.get_name() == *name);
        section(title, names.iter().filter_map(find).collect());
    }
    let grouped = |name: &str| GROUPS.iter().any(|(_, names)| names.contains(&name));
    section(
        "Used by murmur itself, or for status bars and scripts",
        visible().filter(|c| !grouped(c.get_name())).collect(),
    );
    let template = format!(
        "{{about}}\n\n{} murmur [--json] <command> [options]\n\n{text}{}\n{{options}}\
         \n\nRun `murmur <command> --help` for details, and `murmur docs` for the \
         guide.{{after-help}}",
        styled(TITLE, "Usage:"),
        styled(TITLE, "Options"),
    );
    let styles = Styles::styled()
        .header(TITLE)
        .usage(TITLE)
        .literal(COMMAND)
        .placeholder(COMMAND);
    command
        .styles(styles)
        .help_template(template)
        .after_help(format!("{}\n{EXIT_CODES}", styled(TITLE, "Exit codes")))
}

/// Turns clap's message into the form that all errors share.
/// With `secret`, an argument that may be a password or PIN is not repeated.
pub fn usage_error(error: &clap::Error, secret: bool) -> CliError {
    let argument = match error.get(ContextKind::InvalidArg) {
        Some(ContextValue::String(argument)) => argument.as_str(),
        _ => "",
    };
    let stray = match error.kind() {
        ErrorKind::TooManyValues => true,
        ErrorKind::UnknownArgument => !argument.starts_with('-'),
        _ => false,
    };
    // Whatever is wrong with the line, a key of Plane is never repeated.
    if (secret && stray) || error.to_string().contains(PLANE_KEY) {
        return CliError::Usage {
            message: "there is a value that this command does not take".into(),
            fix: "leave it out; murmur asks for the password, PIN or key without showing it".into(),
        };
    }
    let text = error.to_string();
    let first: Vec<_> = text
        .lines()
        .take_while(|line| !line.trim().is_empty())
        .map(str::trim)
        .collect();
    let message = first.join(" ");
    let message = clean(message.strip_prefix("error: ").unwrap_or(&message));
    let tip = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("tip: "))
        .map(clean);
    let usage = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("Usage: "))
        .map(|usage| format!("use `{}`", clean(usage)));
    let known = error.get(ContextKind::SuggestedSubcommand);
    let meant = match (error.get(ContextKind::InvalidSubcommand), known) {
        (Some(ContextValue::String(typed)), Some(ContextValue::Strings(names))) => {
            closest(typed, names.iter().map(String::as_str))
        }
        _ => None,
    };
    let in_room = match error.get(ContextKind::InvalidSubcommand) {
        Some(ContextValue::String(typed)) => in_room(typed),
        _ => None,
    };
    let in_room = in_room.map(|name| format!("did you mean `murmur {name}`?"));
    let meant = in_room.or_else(|| meant.map(|name| format!("did you mean `{name}`?")));
    CliError::Usage {
        message,
        fix: meant
            .or(tip)
            .or(usage)
            .unwrap_or_else(|| "run the command with --help".into()),
    }
}

/// Wraps explanatory text to a comfortable reading width.
pub fn paragraph(text: &str, width: Option<usize>) -> String {
    wrap(text, width.map(|width| width.min(80))).join("\n") + "\n"
}
