//! `murmur --help`: commands in groups, and the exit codes.

use clap::{
    Command,
    error::{ContextKind, ContextValue, ErrorKind},
};

use crate::{
    CliError,
    text::{clean, wrap},
};

const GROUPS: [(&str, &[&str]); 5] = [
    ("Start here", &["setup", "join", "doctor", "explain"]),
    (
        "See what is happening",
        &["status", "watch", "agents", "inbox", "history", "transfers"],
    ),
    ("Send and share", &["send", "clip", "files", "approvals"]),
    (
        "Manage",
        &[
            "policy", "teams", "machines", "session", "web", "pin", "leave",
        ],
    ),
    ("murmur itself", &["storage", "service", "update"]),
];

const EXIT_CODES: &str = "\
Exit codes:
  0    Done
  1    It failed, a message was rejected, or doctor found a problem
  2    The command line is wrong or incomplete
  3    The murmur daemon cannot be reached
  4    Nothing was changed because you answered no
  130  Interrupted with Ctrl+C";

/// Commands without a group, such as those the binary adds, are listed last.
pub fn grouped(command: Command) -> Command {
    let mut text = String::new();
    let mut section = |title: &str, commands: Vec<&Command>| {
        if commands.is_empty() {
            return;
        }
        text += &format!("{title}:\n");
        for item in commands {
            let about = item.get_about().map(ToString::to_string);
            text += &format!("  {:<10} {}\n", item.get_name(), about.unwrap_or_default());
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
        "More",
        visible().filter(|c| !grouped(c.get_name())).collect(),
    );
    let template = format!(
        "{{about}}\n\nUsage: murmur [--json] <command> [options]\n\n{text}Options:\n{{options}}\
         \n\nRun `murmur <command> --help` for details.{{after-help}}"
    );
    command.help_template(template).after_help(EXIT_CODES)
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
    if secret && stray {
        return CliError::Usage {
            message: "there is a value that this command does not take".into(),
            fix: "leave it out; murmur asks for the password or PIN without showing it".into(),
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
    CliError::Usage {
        message,
        fix: tip
            .or(usage)
            .unwrap_or_else(|| "run the command with --help".into()),
    }
}

/// Wraps explanatory text to a comfortable reading width.
pub fn paragraph(text: &str, width: Option<usize>) -> String {
    wrap(text, width.map(|width| width.min(80))).join("\n") + "\n"
}
