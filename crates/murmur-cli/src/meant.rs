//! Finds what somebody probably meant to type.

use murmur_client::ClientError;
use murmur_core::{CoreError, Diagnostic};
use murmur_proto::Status;

use crate::{CliError, Env, daemon::Daemon, env::machine_name};

/// How many letters are missing, extra, wrong or swapped with the next one.
pub fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<_>, Vec<_>) = (a.chars().collect(), b.chars().collect());
    let mut before = vec![0; b.len() + 1];
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let changed = usize::from(a[i - 1] != b[j - 1]);
            row[j] = (last[j - 1] + changed).min(last[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(before[j - 2] + 1);
            }
        }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()]
}

/// The one that is most like what was typed, if any is close to it.
pub fn closest<'a>(typed: &str, names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let typed = typed.to_lowercase();
    let limit = (typed.chars().count() / 3).min(2);
    names
        .into_iter()
        .map(|name| (distance(&typed, name), name))
        .filter(|(distance, _)| *distance <= limit)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, name)| name)
}

/// These say themselves which name would do.
impl From<murmur_core::NameError> for CliError {
    fn from(error: murmur_core::NameError) -> Self {
        Self::Core(error.into())
    }
}

/// Adds the right name to an error about a wrong one.
pub async fn explain(env: &Env, error: CliError) -> CliError {
    let Some(meant) = guess(env, &error).await else {
        return error;
    };
    CliError::Meant {
        fix: format!("did you mean `{meant}`? Otherwise {}", error.fix()),
        error: Box::new(error),
    }
}

async fn guess(env: &Env, error: &CliError) -> Option<String> {
    match error {
        CliError::Core(CoreError::InvalidLabel(typed)) => {
            machine_name(typed).map(|name| name.to_string())
        }
        CliError::Core(CoreError::InvalidAddress(typed)) => {
            address(&status(env).await?, typed.trim())
        }
        CliError::Client(ClientError::Refused(failure)) => {
            // The daemon's texts end with the name that it did not find.
            let typed = failure.message.rsplit(' ').next()?;
            match failure.code.as_str() {
                "agent.unknown" => address(&status(env).await?, typed),
                "machine.unknown" => {
                    let status = status(env).await?;
                    let names = status.machines.iter().map(|machine| machine.name.as_str());
                    closest(typed, names).map(String::from)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

async fn status(env: &Env) -> Option<Status> {
    Daemon::connect(env).await.ok()?.status().await.ok()
}

/// Names without a machine are common, so those are completed.
fn address(status: &Status, typed: &str) -> Option<String> {
    let agents = || {
        status.machines.iter().flat_map(|machine| {
            let full = move |name: &str| (name.to_owned(), format!("{name}@{}", machine.name));
            machine.agents.iter().map(move |a| full(a.name.as_str()))
        })
    };
    let all: Vec<_> = agents().collect();
    let same: Vec<_> = all.iter().filter(|(name, _)| name == typed).collect();
    match same.as_slice() {
        [(_, full)] => Some(full.clone()),
        [] if !typed.contains('@') => {
            let name = closest(typed, all.iter().map(|(name, _)| name.as_str()))?;
            let found = all.iter().find(|(known, _)| known == name)?;
            Some(found.1.clone())
        }
        [] => closest(typed, all.iter().map(|(_, full)| full.as_str())).map(String::from),
        // Which of them is a question only the Human can answer.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closest_name_comes_first_and_strangers_are_not_suggested() {
        let names = ["setup", "rooms", "status", "send"];
        for (typed, meant) in [
            ("statsu", Some("status")),
            ("STATUS", Some("status")),
            ("sedn", Some("send")),
            ("setp", Some("setup")),
            ("reviewer", None),
            ("x", None),
        ] {
            assert_eq!(closest(typed, names), meant, "{typed}");
        }
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("ab", "ba"), 1);
    }
}
