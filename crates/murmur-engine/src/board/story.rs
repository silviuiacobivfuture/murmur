//! Who did what to a task, for those who look in Plane: one text for each task, in the
//! language of the room. All machines make the same text from the same log, so it does not
//! matter which one writes it.

mod words;

use std::collections::BTreeSet;

use murmur_proto::{AgentRef, Language, TaskId, TaskPart, day_of};

pub(super) use self::words::Kind;
use self::words::{HEAD, LEFT_OUT, SOMEBODY, of};
use super::state::{Fold, Step};
use crate::Engine;

/// The newest steps. Nobody reads more in a comment.
const MOST: usize = 80;
const DAY: u64 = 24 * 60 * 60 * 1000;

/// Who did what to one task, since it was made or opened again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Story {
    pub task: TaskId,
    /// When it was opened again. What was before is another story.
    pub began: Option<u64>,
    /// The last step.
    pub at: u64,
    pub text: String,
}

/// Such as 14:05, by UTC as `day_of`.
fn clock(at: u64) -> String {
    let minutes = at % DAY / 60_000;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// `None` if no agent did anything. `name` gives the name that an agent has now.
fn text(
    steps: &[Step],
    language: Language,
    name: impl Fn(&AgentRef) -> Option<String>,
) -> Option<String> {
    let steps = steps.iter().filter(|step| step.kind != Kind::Nothing);
    let steps: Vec<_> = steps.collect();
    steps.iter().find(|step| step.by.is_some())?;
    // Machines are not named in Plane, so two agents with one name get a number.
    let others = steps.iter().filter_map(|step| match &step.kind {
        Kind::Given(agent) | Kind::Reviewer(agent) => Some(agent),
        _ => None,
    });
    let agents: BTreeSet<_> = steps
        .iter()
        .filter_map(|step| step.by.as_ref())
        .chain(others)
        .collect();
    let named = |agent: &AgentRef| {
        let Some(own) = name(agent) else {
            return of(language, SOMEBODY).to_owned();
        };
        let before = agents.iter().take_while(|one| **one != agent);
        match before
            .filter(|one| name(one).as_ref() == Some(&own))
            .count()
        {
            0 => own,
            count => format!("{own}-{}", count + 1),
        }
    };
    let mut lines = vec![of(language, HEAD).to_owned()];
    let left_out = steps.len().saturating_sub(MOST);
    if left_out > 0 {
        lines.push(String::new());
        lines.push(of(language, LEFT_OUT).replace("{}", &left_out.to_string()));
    }
    let mut day = String::new();
    for step in &steps[left_out..] {
        let today = day_of(step.at);
        if today != day {
            lines.extend([String::new(), today.clone()]);
            day = today;
        }
        let words = of(language, step.kind.words());
        let words = match &step.kind {
            Kind::Given(agent) | Kind::Reviewer(agent) => words.replace("{}", &named(agent)),
            _ => words.to_owned(),
        };
        let who = match (&step.by, step.part) {
            // It does that in the name of the lead, which knows nothing of it.
            (_, TaskPart::Murmur) if step.kind.is_by_murmur() => "murmur · ".into(),
            (Some(agent), _) => format!("{} · ", named(agent)),
            (None, TaskPart::Murmur) => "murmur · ".into(),
            // The Human is not named there.
            (None, _) => String::new(),
        };
        lines.push(format!("{} · {who}{words}", clock(step.at)));
    }
    Some(lines.join("\n"))
}

impl Fold {
    fn story(
        &self,
        language: Language,
        name: impl Fn(&AgentRef) -> Option<String>,
    ) -> Option<(u64, String)> {
        let last = self.steps.iter().rev();
        let last = last.clone().find(|step| step.kind != Kind::Nothing)?;
        Some((last.at, text(&self.steps, language, name)?))
    }
}

impl Engine {
    /// Who did what to each task in Plane that had a step since then. A task with
    /// something that Plane does not have yet comes later.
    pub fn stories(&self, since: u64) -> Vec<Story> {
        let language = self.room_settings().language;
        let name = |agent: &AgentRef| Some(self.address_of(agent)?.agent.to_string());
        let views = self.board.views().into_iter();
        let sent = views.filter(|view| {
            matches!(view.id, TaskId::Plane { .. })
                && view.is_sent()
                && view.fold.steps.last().is_some_and(|step| step.at >= since)
        });
        let stories = sent.filter_map(|view| {
            let (at, text) = view.fold.story(language, name)?;
            Some(Story {
                task: view.id.clone(),
                began: view.fold.began,
                at,
                text,
            })
        });
        stories.collect()
    }
}

#[cfg(test)]
mod tests {
    use murmur_core::MachineId;
    use murmur_proto::TaskState;

    use super::{super::text::Did, *};

    fn agent(machine: u8, name: &str) -> AgentRef {
        AgentRef {
            machine: MachineId([machine; 32]),
            agent: name.parse().unwrap(),
        }
    }

    fn step(at: u64, by: Option<AgentRef>, kind: Kind) -> Step {
        Step {
            at,
            by,
            part: TaskPart::Worker,
            state: TaskState::InWork,
            note: "the note".into(),
            did: Did::Moved,
            kind,
        }
    }

    fn told(steps: &[Step], language: Language) -> Option<String> {
        text(steps, language, |agent| Some(agent.agent.to_string()))
    }

    const NOON: u64 = 1_800_014_400_000;

    #[test]
    fn each_step_has_its_time_and_its_agent() {
        let (api, web) = (agent(1, "api"), agent(2, "web"));
        let steps = [
            step(NOON, Some(api.clone()), Kind::Made),
            step(NOON + 60_000, None, Kind::Given(web.clone())),
            step(NOON + 120_000, Some(web.clone()), Kind::Nothing),
            step(NOON + DAY, Some(web), Kind::Finished),
        ];
        let day = day_of(NOON);
        let next = day_of(NOON + DAY);
        let start = clock(NOON);
        assert!(start.ends_with(":00"), "{start}");
        let text = told(&steps, Language::English).unwrap();
        let wanted = format!(
            "Who did what (times in UTC)\n\n{day}\n{start} · api · made\n{} · given to web\n\n\
             {next}\n{start} · web · finished, now in review",
            clock(NOON + 60_000)
        );
        assert_eq!(text, wanted);
        assert!(!text.contains("the note"));
        let german = told(&steps, Language::German).unwrap();
        assert!(german.contains("an web gegeben"), "{german}");
    }

    #[test]
    fn two_agents_with_one_name_are_told_apart_without_their_machines() {
        let steps = [
            step(NOON, Some(agent(1, "api")), Kind::Begun),
            step(NOON, Some(agent(2, "api")), Kind::Accepted),
        ];
        let text = told(&steps, Language::English).unwrap();
        assert!(text.contains("· api · begun"), "{text}");
        assert!(text.contains("· api-2 · accepted"), "{text}");
    }

    #[test]
    fn a_long_story_keeps_its_newest_steps_and_says_so() {
        let steps: Vec<_> = (0..100)
            .map(|at| step(NOON + at * 60_000, Some(agent(1, "api")), Kind::Begun))
            .collect();
        let text = told(&steps, Language::English).unwrap();
        assert!(text.contains("not shown: 20"), "{text}");
        assert_eq!(text.matches("begun").count(), MOST);
        assert!(text.contains(&clock(NOON + 99 * 60_000)));
    }

    /// Nobody needs a comment that says what the Human did themselves.
    #[test]
    fn without_an_agent_there_is_no_story() {
        assert_eq!(
            told(&[step(NOON, None, Kind::Made)], Language::English),
            None
        );
    }
}
