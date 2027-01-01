//! A daemon that keeps the texts for agents: who wrote them, what others propose, and
//! a Claude that helps with them.

use murmur_core::Address;
use murmur_proto::{
    AgentStatus, Author, CONTEXT_BUDGET, ContextAnswer, ContextAsk, ContextEnd, ContextInfo,
    ContextOf, ContextPart, ContextProposal, ContextRead, ContextReply, ContextVersion, ContextWay,
    ContextWish, EntryId, Failure, HelpText, MAX_CONTEXT, Reply, Status,
};

use super::now;

const MINUTE: u64 = 60_000;
const GLOBAL: &str = "Write short sentences.\nRun the tests before you say that something works.\nNever push without a question.";
const ROOM: &str = "## Shop\n\n- Every change needs a test.\n- Prices are in cents, never in floats.\n- Ask before you add a dependency.";
const OWN: &str = "You review Rust code.\nRead the whole change first.\nNever push.";

#[derive(Default)]
pub struct Texts {
    /// By place, the newest first.
    kept: Vec<(ContextOf, Vec<ContextVersion>)>,
    pub proposals: Vec<ContextProposal>,
    pub shared: Vec<Address>,
    subagents: bool,
    /// Answers the next help with this.
    pub refuse: Option<Failure>,
    count: u64,
}

fn version(id: &str, text: &str, ago: u64) -> ContextVersion {
    ContextVersion {
        id: id.into(),
        text: text.into(),
        by: Author::Human,
        machine: "station".parse().ok(),
        at: now() - ago * MINUTE,
        from: None,
        unseen: false,
    }
}

/// The first agent of this Human. An empty room has none, and then nobody has this name.
pub fn reviewer(status: &Status) -> Address {
    let machine = &status.machines[0];
    Address {
        agent: machine
            .agents
            .first()
            .map_or_else(|| "nobody".parse().unwrap(), |agent| agent.name.clone()),
        machine: machine.name.clone(),
    }
}

impl Texts {
    pub fn sample(status: &Status) -> Self {
        let own = reviewer(status);
        let mut old = version("aa-3", "You review code.\nNever push.", 3_000);
        old.machine = "laptop".parse().ok();
        let mut twin = version("aa-6", "Write short sentences.", 90);
        twin.unseen = true;
        let mut agreed = version("aa-7", OWN, 47);
        agreed.from = Some(own.to_string());
        Self {
            kept: vec![
                (
                    ContextOf::Global,
                    vec![
                        version("aa-9", GLOBAL, 12),
                        twin,
                        version("aa-2", "Be brief.", 9_000),
                    ],
                ),
                (ContextOf::Room, vec![version("aa-8", ROOM, 30)]),
                (ContextOf::Agent(own), vec![agreed, old]),
            ],
            ..Self::default()
        }
    }

    pub fn proposal(&self, of: ContextOf, by: Author, text: &str, why: &str) -> ContextProposal {
        let now_text = self.now(&of);
        let wish = ContextWish {
            way: ContextWay::Add,
            text: text.into(),
            why: why.into(),
        };
        ContextProposal {
            id: EntryId {
                author: murmur_core::MachineId([7; 32]),
                sequence: 900 + self.proposals.len() as u64,
            },
            result: Some(wish.over(&now_text)),
            now: Some(now_text),
            over: self.version(&of),
            of,
            by,
            machine: "station".parse().unwrap(),
            human: None,
            at: now() - 5 * MINUTE,
            way: wish.way,
            text: wish.text,
            why: wish.why,
            is_yours: true,
            answer: None,
        }
    }

    /// An agent of this Human wants more in its text.
    pub fn propose(&mut self, status: &Status) {
        let own = reviewer(status);
        let one = self.proposal(
            ContextOf::Agent(own.clone()),
            Author::Agent(own.agent),
            "Run `cargo clippy` too.",
            "It finds <b>most</b> of what I would write anyway.",
        );
        self.proposals.push(one);
    }

    fn versions(&self, of: &ContextOf) -> &[ContextVersion] {
        let found = self.kept.iter().find(|(place, _)| place == of);
        found.map_or(&[], |(_, versions)| versions)
    }

    pub fn now(&self, of: &ContextOf) -> String {
        let first = self.versions(of).first();
        first.map_or(String::new(), |one| one.text.clone())
    }

    fn version(&self, of: &ContextOf) -> String {
        let first = self.versions(of).first();
        first.map_or(String::new(), |one| one.id.clone())
    }

    /// Also as if another machine did it.
    pub fn write(&mut self, of: &ContextOf, text: &str, machine: &str) {
        self.count += 1;
        let mut new = version(&format!("bb-{}", self.count), text, 0);
        new.machine = machine.parse().ok();
        match self.kept.iter_mut().find(|(place, _)| place == of) {
            Some((_, versions)) => versions.insert(0, new),
            None => self.kept.push((of.clone(), vec![new])),
        }
    }
}

fn refused(code: &str, message: &str) -> Reply {
    Reply::Failed(Failure {
        code: code.into(),
        message: message.into(),
        why: "a machine of yours wrote it at the same time".into(),
        fix: "look at the new text and try again".into(),
    })
}

/// Whether the agent belongs to somebody else.
fn is_foreign(status: &Status, of: &ContextOf) -> bool {
    let ContextOf::Agent(agent) = of else {
        return false;
    };
    let mut machines = status.machines.iter();
    machines.any(|one| one.name == agent.machine && one.is_foreign)
}

fn info(texts: &Texts, status: &Status, of: ContextOf) -> ContextInfo {
    let is_foreign = is_foreign(status, &of);
    let shared = matches!(&of, ContextOf::Agent(agent) if texts.shared.contains(agent));
    ContextInfo {
        versions: match is_foreign && !shared {
            true => Vec::new(),
            false => texts.versions(&of).to_vec(),
        },
        most: MAX_CONTEXT,
        may_write: !is_foreign,
        shared,
        subagents: texts.subagents,
        notes: Vec::new(),
        of,
    }
}

fn read(texts: &Texts, agent: &Address) -> ContextRead {
    let places = [
        ("global", ContextOf::Global),
        ("room", ContextOf::Room),
        ("agent", ContextOf::Agent(agent.clone())),
    ];
    let whole: usize = places
        .iter()
        .map(|(_, of)| texts.now(of).chars().count())
        .sum();
    let part = |(key, of): (&str, ContextOf)| {
        let text = texts.now(&of);
        (!text.is_empty()).then(|| ContextPart {
            key: key.into(),
            cut: whole > CONTEXT_BUDGET && text.chars().count() > CONTEXT_BUDGET / 3,
            text,
            mark: "1".into(),
        })
    };
    ContextRead {
        intro: "How you work.".into(),
        parts: places.into_iter().filter_map(part).collect(),
        subagents: texts.subagents,
        notes: Vec::new(),
    }
}

pub fn answer(texts: &mut Texts, status: &Status, ask: &ContextAsk) -> Reply {
    Reply::Context(match ask {
        ContextAsk::Show { of } => ContextReply::Text(info(texts, status, of.clone())),
        ContextAsk::AsRead { agent, .. } => ContextReply::Read(read(texts, agent)),
        ContextAsk::Proposals => ContextReply::Proposals {
            proposals: texts.proposals.clone(),
        },
        ContextAsk::Set { of, text, over, .. } => {
            if over.as_ref().is_some_and(|over| *over != texts.version(of)) {
                return refused("context.changed", "the text changed meanwhile");
            }
            texts.write(of, text, "station");
            return Reply::Done;
        }
        ContextAsk::Back { of, version } => {
            let all = texts.versions(of).iter();
            let found = all.clone().find(|one| Some(&one.id) == version.as_ref());
            let text = found.map(|one| one.text.clone()).unwrap_or_default();
            texts.write(of, &text, "station");
            return Reply::Done;
        }
        ContextAsk::Propose {
            of, way, text, why, ..
        } => {
            let mut one = texts.proposal(of.clone(), Author::Human, text, why);
            (one.way, one.is_yours) = (*way, false);
            (one.now, one.result) = (None, None);
            texts.proposals.push(one.clone());
            ContextReply::Waits { proposal: one }
        }
        ContextAsk::Accept { id, text, over, .. } => {
            let place = texts.proposals.iter().position(|one| one.id == *id);
            let one = texts.proposals.remove(place.unwrap());
            if *over != texts.version(&one.of) {
                texts.proposals.push(one);
                return refused("context.changed", "the text changed meanwhile");
            }
            let whole = text.clone().or(one.result).unwrap_or_default();
            texts.write(&one.of, &whole, "station");
            return Reply::Done;
        }
        ContextAsk::Refuse { id, .. } | ContextAsk::Withdraw { id } | ContextAsk::Seen { id } => {
            texts.proposals.retain(|one| one.id != *id);
            return Reply::Done;
        }
        ContextAsk::Share { agent, shared } => {
            texts.shared.retain(|one| one != agent);
            if *shared {
                texts.shared.push(agent.clone());
            }
            return Reply::Done;
        }
        ContextAsk::Subagents { on } => {
            texts.subagents = *on;
            return Reply::Done;
        }
        ContextAsk::Help(ask) => {
            if let Some(failure) = texts.refuse.take() {
                return Reply::Failed(failure);
            }
            let first = ask.text.lines().next().unwrap_or("You review code.");
            ContextReply::Help(HelpText {
                text: format!(
                    "{first}\nRead the whole change first.\n\n## Rules\n\n- {}",
                    ask.wish
                ),
                note: "I made it shorter and put your wish into a list.".into(),
                machine: "station".parse().unwrap(),
            })
        }
        ContextAsk::StopHelp { .. } => return Reply::Done,
    })
}

/// Plays what the preview is told. Returns whether it knows the word.
pub fn play(command: &str, texts: &mut Texts, status: &mut Status) -> bool {
    let theirs = status.machines.iter().find(|one| one.is_foreign);
    let theirs = theirs.and_then(|one| {
        let agent = one.agents.first()?.name.clone();
        Some(ContextOf::Agent(Address {
            agent,
            machine: one.name.clone(),
        }))
    });
    match command {
        "text proposal" => texts.propose(status),
        "text other" => {
            let mut one = texts.proposal(
                ContextOf::Agent(reviewer(status)),
                Author::Human,
                "Answer me in English.",
                "I read no French.",
            );
            one.human = "ann".parse().ok();
            one.machine = "tablet".parse().unwrap();
            texts.proposals.push(one);
        }
        "text meanwhile" => texts.write(
            &ContextOf::Global,
            "Write short sentences.\nAsk early.",
            "laptop",
        ),
        "text long" => {
            let line = "Say what the agent cannot find out itself, and nothing else.\n";
            texts.write(&ContextOf::Room, line.repeat(60).trim(), "station");
        }
        "text shown" => {
            if let Some(ContextOf::Agent(agent)) = &theirs {
                texts.shared.push(agent.clone());
                texts.write(&ContextOf::Agent(agent.clone()), OWN, "station");
            }
        }
        "text refused" => {
            if let Some(of) = theirs {
                let mut one = texts.proposal(
                    of,
                    Author::Human,
                    "Answer me in English.",
                    "I read no French.",
                );
                one.is_yours = false;
                one.answer = Some(ContextAnswer {
                    how: ContextEnd::Refused,
                    note: "It writes for the others too.".into(),
                    at: now() - 2 * MINUTE,
                });
                texts.proposals.push(one);
            }
        }
        "text no-claude" => {
            texts.refuse = Some(Failure {
                code: "context.no_claude".into(),
                message: "none of your machines in this room can ask Claude now".into(),
                why: "Claude Code writes the text, on this machine or another one that is on"
                    .into(),
                fix: "install Claude Code here, or write the text yourself".into(),
            });
        }
        "text offline" => status.machines[0].agents[0].status = AgentStatus::Offline,
        _ => return false,
    }
    true
}

pub fn asked(seen: &[murmur_proto::Request]) -> Vec<ContextAsk> {
    let ask = |request: &murmur_proto::Request| match request {
        murmur_proto::Request::Context(ask) => Some(ask.clone()),
        _ => None,
    };
    seen.iter().filter_map(ask).collect()
}

/// Reading needs no PIN.
pub fn is_open(ask: &ContextAsk) -> bool {
    matches!(
        ask,
        ContextAsk::Show { .. }
            | ContextAsk::AsRead { .. }
            | ContextAsk::Proposals
            | ContextAsk::StopHelp { .. }
    )
}
