//! What an update does after the new program is in place, one line for each.

use std::{path::Path, time::Duration};

use murmur_client::Client;
use murmur_proto::{ArrangeAsk, Failure, Moved, Reply, Request, StepState};
use murmur_update::Version;
use tokio::time::timeout;

use super::{murmur, running_version};
use crate::{hotkeys::refresh::Refreshed, moving_on, plugin};

/// Asking Claude Code which sessions there are.
const CLAUDES: Duration = Duration::from_secs(8);

/// Returns what went wrong, for the machine that asked for the update.
pub(super) async fn finish(program: &Path, version: &Version) -> Option<Failure> {
    if let Some(running) = running_version().await
        && running != version.to_string()
    {
        eprintln!("The daemon still runs {running}. Start it again to use the new version.");
    }
    if let Some(moved) = steps(program) {
        for step in &moved.steps {
            eprintln!("{}", moving_on::in_words(step));
        }
        return failed(&moved);
    }
    // One of 0.8 or older, as after a rollback.
    let keys = hotkeys(program);
    if !plugin::folder().exists() {
        return keys;
    }
    if murmur(program, &["plugin", "install"]).is_none() {
        eprintln!("The Claude Code plugin is still the old one. Run `murmur plugin install`.");
        return keys.or_else(|| {
            Some(Failure {
                code: "claude.plugin_failed".into(),
                message: "murmur is updated, but its Claude Code plugin is not".into(),
                why: "`murmur plugin install` failed".into(),
                fix: "run `murmur plugin install` on that machine".into(),
            })
        });
    }
    eprintln!("Claude Code plugin: up to date.");
    let open = timeout(CLAUDES, open_claudes()).await.ok().flatten();
    if let Some(line) = sessions(open) {
        eprintln!("{line}");
    }
    keys
}

/// The other program does all of its steps. `None` if it does not know that command.
fn steps(program: &Path) -> Option<Moved> {
    let output = std::process::Command::new(program)
        .args([moving_on::NAME, "--json"])
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    moved(&String::from_utf8_lossy(&output.stdout))
}

fn moved(output: &str) -> Option<Moved> {
    let moved = serde_json::from_str::<Moved>(output.lines().last()?).ok()?;
    (!moved.version.is_empty()).then_some(moved)
}

/// For the machine that asked. It sees the rest in the list of machines.
fn failed(moved: &Moved) -> Option<Failure> {
    let mut steps = moved.steps.iter();
    let step = steps.find(|step| step.state == StepState::Failed)?;
    Some(Failure {
        code: "update.waits".into(),
        message: format!("murmur is updated, but one part is not: {}", step.said),
        why: step.why.clone(),
        fix: step.fix.clone(),
    })
}

fn hotkeys(program: &Path) -> Option<Failure> {
    let output = std::process::Command::new(program)
        .args(["hotkeys", "refresh", "--json"])
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    let (line, failure) = told(&String::from_utf8_lossy(&output.stdout));
    if let Some(line) = line {
        eprintln!("{line}");
    }
    failure
}

/// The last line is for this. Older versions print none, and neither does one
/// that finds no keys.
fn told(output: &str) -> (Option<String>, Option<Failure>) {
    let last = output.lines().last().unwrap_or_default();
    let Ok(done) = serde_json::from_str::<Refreshed>(last) else {
        return (None, None);
    };
    let line = match (&done.failure, done.change) {
        (Some(failure), _) => format!(
            "Hotkeys: not updated. {}. What to do: {}.",
            failure.why, failure.fix
        ),
        (None, Some(change)) => format!("Hotkeys: {change}"),
        (None, None) => "Hotkeys: up to date.".into(),
    };
    (Some(line), done.failure)
}

/// `None` if it is not known, such as with a PIN.
async fn open_claudes() -> Option<usize> {
    let mut client = Client::connect(&murmur_client::default_path()).await.ok()?;
    let ask = Request::Arrange(ArrangeAsk::FindClaudes);
    match client.request(&ask).await.ok()? {
        Reply::Claudes {
            claudes,
            failure: None,
        } => Some(claudes.iter().filter(|claude| claude.is_open).count()),
        _ => None,
    }
}

/// The one thing that murmur cannot do itself.
fn sessions(open: Option<usize>) -> Option<String> {
    let which = match open {
        Some(0) => return None,
        Some(1) => "1 Claude session is open and still uses the old version. Close it".into(),
        Some(count) => {
            format!("{count} Claude sessions are open and still use the old version. Close them")
        }
        None => "Open Claude sessions still use the old version. Close them".to_owned(),
    };
    Some(format!("Only you can do this: {which} and start again."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_part_gets_one_line() {
        let line = |output: &str| told(output).0.unwrap_or_default();
        assert_eq!(
            line("✓ Changed a file\n{\"version\":\"1\"}"),
            "Hotkeys: up to date."
        );
        let changed = r#"{"version":"1","change":"These keys now work as well: F9."}"#;
        assert!(line(changed).contains("work as well: F9"));
        let failed = r#"{"failure":{"code":"a.b","message":"m","why":"w","fix":"f"}}"#;
        assert_eq!(line(failed), "Hotkeys: not updated. w. What to do: f.");
        assert!(told(failed).1.is_some());
        // The version before this one, after a rollback.
        assert_eq!(told("✓ Nothing had to change.\n"), (None, None));
    }

    #[test]
    fn a_step_that_failed_goes_to_the_machine_that_asked() {
        let said = "✓ Changed a file\n{\"version\":\"1.0.0\",\"steps\":[\
            {\"step\":\"keys\",\"state\":\"done\",\"said\":\"a\"},\
            {\"step\":\"plugin\",\"state\":\"failed\",\"said\":\"b\",\"why\":\"c\",\"fix\":\"d\"}]}";
        let failure = failed(&moved(said).unwrap()).unwrap();
        assert_eq!((&*failure.why, &*failure.fix), ("c", "d"));
        // What 0.8 says to a command that it does not know, and nothing at all.
        assert_eq!((moved("{}"), moved("")), (None, None));
    }

    #[test]
    fn open_sessions_are_counted_if_possible() {
        assert_eq!(sessions(Some(0)), None);
        assert!(sessions(Some(1)).unwrap().contains("1 Claude session is"));
        assert!(sessions(Some(3)).unwrap().contains("3 Claude sessions are"));
        assert!(sessions(None).unwrap().contains("Open Claude sessions"));
    }
}
