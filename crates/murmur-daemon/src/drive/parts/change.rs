//! What the Human changes in the Claude Code of an agent. Something new that can run there
//! needs the password of murmur, since the PIN is often known to programs on the way.

use std::cmp::Ordering;

use murmur_core::Address;
use murmur_proto::{
    ClaudeChange, ClaudeRefused, ClaudeScope, DriveReply, KEY_MASK, McpDraft, MemoryFile, RunAsk,
    Secret,
};
use serde_json::Value;

use super::{
    files::Places,
    is_folder, memory, places,
    servers::{self, Found},
};
use crate::{
    ControlError, DaemonError, OwnError, RoleError, clients::By, drive::Who, guard::blocking,
    house::House, hub::Hub, own, start, versions::compare,
};

/// The shortest beginning of a key that is taken out where a text was cut.
const MIN_CUT: usize = 4;

/// The first Claude Code that reads a server from its input.
const READS_INPUT: &str = "2.1.327";

/// What shows that the Human wants it.
pub(crate) enum Yes<'a> {
    /// Not yet. It only says what would happen.
    Asked,
    /// On this machine, with what they typed.
    Here(&'a By, Option<Secret>),
    /// From another machine, which proved the password or only the PIN.
    Far { is_password: bool },
}

pub(crate) async fn change(
    house: &House,
    hub: &Hub,
    agent: &Address,
    change: ClaudeChange,
    yes: Yes<'_>,
) -> Result<DriveReply, DaemonError> {
    change.check()?;
    // Another machine can name any agent, and this one changes only its own.
    let is_here = hub.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>(engine.own_machine(&agent.machine)? == engine.id())
    })?;
    if !is_here {
        return Err(ControlError::NotOffered.into());
    }
    let (places, folder) = places(house, hub, &agent.agent)?;
    let found = {
        let places = places.clone();
        blocking(move || Ok(servers::found(&places, &mut Vec::new()))).await?
    };
    let plan = match &change {
        ClaudeChange::PutMemory { file, text, over } => {
            let (places, file, before) = (places.clone(), *file, over.clone());
            blocking(move || Ok(memory::check(&places, file, before.as_ref()))).await??;
            Plan::Write(file, text.clone(), over.clone())
        }
        change => plan(change, &found)?,
    };
    // Later, the server of before would be gone already.
    if let Plan::Save { new: Some(_), .. } = &plan {
        Claude::in_folder(house, &places, &folder)?
            .can_add()
            .await?;
    }
    let password = change.needs_password();
    match yes {
        Yes::Asked => {
            if password && house.own.group().is_none() {
                return Err(OwnError::NoPassword.into());
            }
            return Ok(DriveReply::Asks {
                lines: change.effects(),
                password,
            });
        }
        Yes::Here(by, typed) if password => {
            let typed = typed.ok_or(ClaudeRefused::Password)?;
            by.compared.note(&own::password::typed(house, typed).await?);
        }
        Yes::Far { is_password: false } if password => {
            return Err(ClaudeRefused::Password.into());
        }
        Yes::Here(..) | Yes::Far { .. } => {}
    }
    match plan {
        Plan::Ask(words) => {
            let conversation = super::mark(&super::find(hub, &agent.agent)?.session);
            let run = RunAsk {
                command: "mcp".into(),
                words,
                conversation,
            };
            super::super::run(house, hub, agent, run, Who::Human).await
        }
        Plan::Write(file, text, over) => {
            // The one for all folders is somewhere else.
            if file != MemoryFile::All {
                is_folder(&folder).ok_or_else(|| ClaudeRefused::Missing(folder.clone()))?;
            }
            blocking(move || Ok(memory::put(&places, file, &text.0, over.as_ref()))).await??;
            Ok(DriveReply::Changed {
                text: change.done(),
                restart: change.waits_for_start(),
            })
        }
        Plan::Save { name, scope, new } => {
            let claude = Claude::in_folder(house, &places, &folder)?;
            claude.save(&name, scope, new.as_ref(), &found).await?;
            hub.changed();
            Ok(DriveReply::Changed {
                text: change.done(),
                restart: change.waits_for_start(),
            })
        }
    }
}

enum Plan {
    /// The Claude of the agent does it, by `/mcp` with these words.
    Ask(String),
    /// The text of a file, over the one with this mark.
    Write(MemoryFile, Secret, Option<String>),
    /// `new` takes the place of what is there. `None`: nothing does.
    Save {
        name: String,
        scope: ClaudeScope,
        new: Option<Value>,
    },
}

/// Everything that can be wrong is found here, before the question.
fn plan(change: &ClaudeChange, found: &[Found]) -> Result<Plan, DaemonError> {
    let at = |name: &str, scope| {
        let mut all = found.iter();
        all.find(|one| one.name == name && one.scope == scope)
    };
    Ok(match change {
        ClaudeChange::PutServer {
            name,
            scope,
            server,
            replaces,
        } => {
            let was = at(name, *scope);
            match (was, replaces) {
                (Some(_), false) => return Err(ClaudeRefused::Exists(name.clone()).into()),
                (None, true) => return Err(ClaudeRefused::Missing(name.clone()).into()),
                (Some(was), true) if was.shown().fixed => {
                    return Err(ClaudeRefused::NotYours(name.clone()).into());
                }
                _ => {}
            }
            let server: &McpDraft = server;
            Plan::Save {
                name: name.clone(),
                scope: *scope,
                new: Some(servers::json(server, was)?),
            }
        }
        ClaudeChange::RemoveServer { name, scope } => {
            at(name, *scope).ok_or_else(|| ClaudeRefused::Missing(name.clone()))?;
            Plan::Save {
                name: name.clone(),
                scope: *scope,
                new: None,
            }
        }
        // Also those that only the Claude knows, so it says itself if there is none.
        ClaudeChange::TurnServer { name, on: true } => Plan::Ask(format!("enable {name}")),
        ClaudeChange::TurnServer { name, .. } if name == "plugin:murmur:murmur" => {
            return Err(ClaudeRefused::Murmurs.into());
        }
        ClaudeChange::TurnServer { name, .. } => Plan::Ask(format!("disable {name}")),
        ClaudeChange::ReconnectServer { name } => Plan::Ask(format!("reconnect {name}")),
        // The screens for them come later.
        _ => return Err(ControlError::NotOffered.into()),
    })
}

/// `claude` in the folder of an agent, as its Human would run it there.
struct Claude<'a> {
    house: &'a House,
    folder: std::path::PathBuf,
}

impl<'a> Claude<'a> {
    fn in_folder(house: &'a House, places: &Places, folder: &str) -> Result<Self, DaemonError> {
        let gone = || ClaudeRefused::Unreadable(places.folder.to_string_lossy().into_owned());
        let folder = is_folder(folder).ok_or_else(gone)?;
        Ok(Self { house, folder })
    }

    async fn can_add(&self) -> Result<(), DaemonError> {
        // It would refuse the new server, and then also the old one.
        if !self.starter()?.around.is_empty() {
            return Err(ClaudeRefused::Inside.into());
        }
        let said = self.run(&["--version"], None).await?;
        // Such as `2.1.358 (Claude Code)`.
        let version = said.split_whitespace().next().unwrap_or_default();
        let is_plain = |c: char| c.is_ascii_alphanumeric() || ".-+".contains(c);
        let version: String = version.chars().filter(|c| is_plain(*c)).take(40).collect();
        match compare(&version, READS_INPUT) {
            Ordering::Less => {
                let is_known = version.starts_with(|c: char| c.is_ascii_digit());
                Err(ClaudeRefused::Old(if is_known { version } else { String::new() }).into())
            }
            _ => Ok(()),
        }
    }

    fn starter(&self) -> Result<&start::Starter, DaemonError> {
        let starter = self.house.starter.as_ref();
        Ok(starter.ok_or(RoleError::StartUnsupported)?)
    }

    async fn run(&self, args: &[&str], server: Option<&Value>) -> Result<String, DaemonError> {
        let starter = self.starter()?;
        let mut claude = start::claude_with(&starter.find).await?;
        claude.args(args).current_dir(&self.folder);
        // Claude Code takes some changes only outside of a session. That is its decision, so
        // it sees where the daemon was started.
        claude.envs(starter.around.iter().map(|(name, value)| (name, value)));
        let input = server.map(ToString::to_string).unwrap_or_default();
        let done = start::run_with(claude, input.into_bytes()).await;
        done.map_err(|error| match error {
            DaemonError::Role(RoleError::ClaudeFailed(why)) => {
                let keys = server.map(servers::keys_in).unwrap_or_default();
                ClaudeRefused::Failed(without_keys(&why, keys)).into()
            }
            other => other,
        })
    }

    async fn add(&self, name: &str, scope: ClaudeScope, server: &Value) -> Result<(), DaemonError> {
        let flag = scope.flag().unwrap_or_default();
        // On a command line, every program of this machine could read the keys.
        let args = ["mcp", "add-json", name, "-", "-s", flag];
        self.run(&args, Some(server)).await.map(drop)
    }

    async fn save(
        &self,
        name: &str,
        scope: ClaudeScope,
        new: Option<&Value>,
        found: &[Found],
    ) -> Result<(), DaemonError> {
        let mut all = found.iter();
        let was = all.find(|one| one.name == name && one.scope == scope);
        if was.is_some() {
            let flag = scope.flag().unwrap_or_default();
            self.run(&["mcp", "remove", name, "-s", flag], None).await?;
        }
        let Some(new) = new else {
            return Ok(());
        };
        let added = self.add(name, scope, new).await;
        // The one of before comes back, so that a mistake costs nothing.
        if let (Err(_), Some(was)) = (&added, was) {
            let back = self.add(name, scope, &was.server).await;
            back.map_err(|_| ClaudeRefused::Lost(name.to_owned()))?;
        }
        added
    }
}

/// What Claude Code says can repeat what it was given. It can also be cut inside a key.
fn without_keys(why: &str, mut keys: Vec<String>) -> String {
    // Parts of a longer one must not go first.
    keys.sort_by_key(|key| std::cmp::Reverse(key.len()));
    keys.retain(|key| key.len() >= MIN_CUT && !["stdio", "http"].contains(&key.as_str()));
    let mut why = why.to_owned();
    for key in &keys {
        why = why.replace(key, KEY_MASK);
    }
    for key in &keys {
        let cuts = key.char_indices().map(|(at, _)| at).rev();
        let mut cuts = cuts.take_while(|at| *at >= MIN_CUT);
        if let Some(at) = cuts.find(|at| why.ends_with(&key[..*at])) {
            why.truncate(why.len() - at);
            why += KEY_MASK;
        }
    }
    why
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_comes_back_in_an_error() {
        let keys = || {
            vec![
                "stdio".to_owned(),
                "abc".into(),
                "abcdefgh".into(),
                "abcd".into(),
            ]
        };
        for (said, shown) in [
            ("Invalid: abcdefgh in x", "Invalid: ••• in x"),
            ("Invalid: abcdef", "Invalid: •••ef"),
            ("Invalid: stdio", "Invalid: stdio"),
        ] {
            assert_eq!(without_keys(said, keys()), shown);
        }
        let key = vec!["k1-äbcdefghij".to_owned()];
        assert_eq!(without_keys("Cut at k1-äbcde", key), "Cut at •••");
    }
}
