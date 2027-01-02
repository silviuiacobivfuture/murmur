//! `task_check`: whether a check has to run at all, and what came out of it. A check that
//! passed on a commit says the same on the same commit, so nobody runs it there again.

use murmur_proto::{
    CheckRun, Reply, Sender, TaskAct, TaskAsk, TaskInfo, is_commit, long, still_valid,
};

use super::arguments::TaskCheckArguments;
use crate::{AgentError, clock, frame, text, tools::Caller};

/// Of a command, in a sentence.
const COMMAND: usize = 120;

fn said(run: &CheckRun, now: u64) -> String {
    let who = match &run.by {
        Some(agent) => format!(" by {agent}"),
        None => String::new(),
    };
    let proof = match run.seen {
        true => "murmur saw it",
        false => "murmur did not see it, so this is only its word",
    };
    let ago = long(now.saturating_sub(run.at));
    format!("It passed on this commit {ago} ago{who} ({proof})")
}

impl Caller<'_> {
    pub(crate) async fn task_check(
        &mut self,
        asked: TaskCheckArguments,
    ) -> Result<String, AgentError> {
        let me = self.identify().await?;
        let (task, command) = (asked.task.trim(), asked.command.trim());
        let commit = asked.commit.trim();
        if !is_commit(commit) {
            return Err(AgentError::Arguments(
                "commit has to be what `git rev-parse HEAD` shows, with nothing uncommitted".into(),
            ));
        }
        let from = Sender::Agent(me.address.agent.clone());
        let ran = |passed| TaskAsk::Act {
            from: from.clone(),
            act: TaskAct::Ran {
                task: task.into(),
                command: command.into(),
                commit: commit.into(),
                passed,
                seen: false,
            },
            sure: false,
        };
        if let Some(passed) = asked.passed {
            let next = match passed {
                true => "Nobody has to run this check again on the same commit.",
                false => "Repair what it found, commit, and run it again.",
            };
            return self.done(ran(passed), next).await;
        }
        let Reply::Tasks(list) = self
            .request(TaskAsk::List {
                project: None,
                closed: true,
            })
            .await?
        else {
            return Err(AgentError::UnexpectedReply);
        };
        let is_it = |one: &&TaskInfo| one.key.eq_ignore_ascii_case(task);
        let Some(project) = list.tasks.iter().find(is_it).map(|one| &one.project) else {
            return Err(AgentError::Arguments(format!(
                "there is no task {}",
                frame::key(task)
            )));
        };
        let its = list.tasks.iter().filter(|one| one.project == *project);
        let runs = its.flat_map(|one| &one.place.time.checks);
        let shown = text::quoted(command, COMMAND);
        if let Some(run) = still_valid(runs, command, commit) {
            let said = said(run, text::now());
            // The task has it as well then, so that murmur knows it when it is finished.
            // What cannot be noted is no less true.
            let _ = self.request(ran(true)).await;
            return Ok(format!(
                "Still valid: do not run {shown} again. {said}, and nothing it looks at is \
                 different.\n"
            ));
        }
        let pace = me.status.settings.pace_of(project);
        let may = pace.map_or_else(String::new, |pace| clock::may_test(pace, &me.address) + " ");
        let is_allowed = pace.is_none_or(|pace| pace.may_test(&me.address).is_yes());
        let next = match is_allowed {
            true => format!(
                "No run of {shown} on this commit is known to have passed. Run it, and then call \
                 `task_check` again with `passed`."
            ),
            false => String::new(),
        };
        Ok(format!("{}\n", format!("{may}{next}").trim_end()))
    }
}
