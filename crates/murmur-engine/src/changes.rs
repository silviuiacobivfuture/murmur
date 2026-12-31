//! Changes that wait for the Human's yes: asking for one, and what follows from the
//! answer. Whether the Human gave it is for the daemon to check.

use murmur_core::{Address, Label};
use murmur_proto::{
    AgentRef, ApprovalOf, Author, Change, ChangeInfo, EntryId, Event, MAX_OPEN_CHANGES,
    MAX_ROOM_CHANGES, MAX_WHY, NamedChange, Outcome, Packed, PlanePerson, REFUSED_MILLIS, Refused,
};

use crate::{
    Engine, EngineError,
    change_check::{is_shown, tidy},
    room_log::Asked,
};

/// What was allowed is carried out by the machine concerned, within this time.
const CARRY_OUT_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;
/// The requests that this machine has carried out itself. The newest ones stay.
const CARRIED: &str = "changes_carried";
const MAX_CARRIED: usize = 200;

/// The same wish, whatever was set around it when somebody had it.
fn is_same(one: &Change, other: &Change) -> bool {
    match (one, other) {
        (Change::Include { agent: one, .. }, Change::Include { agent: other, .. }) => one == other,
        _ => one == other,
    }
}

impl Engine {
    /// A change as entries hold it.
    pub fn meant(&self, change: NamedChange) -> Result<Change, EngineError> {
        let agent = |address: Address| {
            Ok(AgentRef {
                machine: self.require_machine(&address.machine)?,
                agent: address.agent,
            })
        };
        let change = change.map(agent, |name: Label| self.require_machine(&name))?;
        Ok(self.as_of_now(change))
    }

    /// A change as people read it. `None` if a machine in it is gone.
    pub fn named(&self, change: &Change) -> Option<NamedChange> {
        let named = change.clone().map(
            |agent| self.address_of(&agent).ok_or(()),
            |machine| self.members.name(machine).ok_or(()),
        );
        let mut named = named.ok()?;
        // Of use to machines only.
        if let Change::Include { settings, .. } = &mut named {
            settings.clear();
        }
        Some(named)
    }

    /// The change with present names, and with the settings that count now.
    fn as_of_now(&self, change: Change) -> Change {
        let state = self.room_state();
        let agent = |agent: AgentRef| {
            Ok::<_, ()>(match self.is_there(&agent) {
                true => agent,
                false => state.new_name(&agent).unwrap_or(agent),
            })
        };
        let Ok(mut change) = change.clone().map(agent, Ok) else {
            return change;
        };
        if let Change::Include { settings, .. } = &mut change {
            *settings = state.in_force().map(|one| one.id).into_iter().collect();
        }
        change
    }

    /// Whether an agent is known by this name now.
    fn is_there(&self, agent: &AgentRef) -> bool {
        match agent.machine == self.id() {
            true => self.agents.has(&agent.agent),
            false => {
                let known = self.agents_on(agent.machine);
                known.iter().any(|info| info.name == agent.agent)
            }
        }
    }

    pub(crate) fn require_author(&self, by: &Author) -> Result<(), EngineError> {
        match by {
            Author::Agent(name) if !self.agents.has(name) => Err(EngineError::NotEnabled),
            _ => Ok(()),
        }
    }

    fn open_changes(&self) -> impl Iterator<Item = (&EntryId, &Asked)> {
        let asked = self.room_log.folded().asked.iter();
        asked.filter(|(id, asked)| {
            asked.answer.is_none() && self.members.contains(id.author)
                // About something that is gone, so it withdraws itself.
                && !asked.change.is_old()
                && asked.change.change().is_none_or(|change| {
                    let change = self.as_of_now(change.clone());
                    self.check_change(&change).is_ok() && self.named(&change).is_some()
                })
        })
    }

    /// Asks the Human for a change. Nothing changes yet. The same request, if it is
    /// open already, is not made twice.
    pub fn ask_change(
        &mut self,
        by: Author,
        change: Change,
        why: &str,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        self.require_author(&by)?;
        let change = self.as_of_now(tidy(change));
        self.check_change(&change)?;
        if self.is_nothing(&change) {
            return Err(Refused::ChangeNothing.into());
        }
        let is_it = |asked: &Asked| {
            let held = asked.change.change().cloned();
            let held = held.map(|held| self.as_of_now(held));
            held.is_some_and(|held| is_same(&held, &change))
        };
        let open: Vec<_> = self.open_changes().collect();
        if let Some((id, _)) = open.iter().find(|(_, asked)| is_it(asked)) {
            return Ok(**id);
        }
        // The Human cannot flood themselves.
        if by != Author::Human {
            let own = self.id();
            let is_agent = matches!(by, Author::Agent(_));
            let same = |(id, asked): &&(&EntryId, &Asked)| id.author == own && asked.by == by;
            if is_agent && open.iter().filter(same).count() >= MAX_OPEN_CHANGES {
                return Err(Refused::ChangesFull(MAX_OPEN_CHANGES).into());
            }
            if open.len() >= MAX_ROOM_CHANGES {
                return Err(Refused::ChangesFull(MAX_ROOM_CHANGES).into());
            }
            let all = self.room_log.folded().asked.values();
            let answers = all
                .filter(|asked| is_it(asked))
                .filter_map(|asked| asked.answer);
            // Of two answers at the same time the no counts.
            let last = answers.max_by_key(|(allow, at)| (*at, !*allow));
            if last.is_some_and(|(allow, at)| !allow && now < at.saturating_add(REFUSED_MILLIS)) {
                return Err(Refused::ChangeRepeated.into());
            }
        }
        let why = why.trim().chars().filter(|c| *c == '\n' || is_shown(*c));
        let why: String = why.take(MAX_WHY).collect();
        self.record_ask(by, why, &change, now)
    }

    /// What a change would do. Fails for one that makes no sense, or that is nothing
    /// new.
    pub fn preview(&self, change: &Change) -> Result<Outcome, EngineError> {
        self.check_change(change)?;
        match self.is_nothing(change) {
            true => Err(Refused::ChangeNothing.into()),
            false => self.outcome(change),
        }
    }

    /// Asks and says yes in one go, for a Human who does it themselves. Whether they
    /// are that is for the caller to check.
    pub fn make_change(&mut self, by: Author, change: Change, now: u64) -> Result<(), EngineError> {
        let change = self.as_of_now(change);
        self.check_change(&change)?;
        let seen = self.outcome(&change)?.seen;
        let waits = self
            .open_changes()
            .find(|(_, asked)| asked.change.change() == Some(&change))
            .map(|(id, _)| *id);
        self.transact(now, |engine| {
            let id = match waits {
                Some(id) => id,
                None => engine.record_ask(by, String::new(), &change, now)?,
            };
            engine.answer_change(id, true, &seen, now)
        })
    }

    /// The lead moves agents between the projects that the Human let into the room,
    /// without a question. False for all that needs the Human's yes, and nothing
    /// changed then.
    pub fn move_as_lead(
        &mut self,
        by: &Author,
        change: &Change,
        now: u64,
    ) -> Result<bool, EngineError> {
        self.require_author(by)?;
        let Change::Work {
            agent,
            project: Some(new),
        } = self.as_of_now(change.clone())
        else {
            return Ok(false);
        };
        let lead = self.lead_ref().filter(|lead| lead.machine == self.id());
        let is_lead =
            matches!((by, &lead), (Author::Agent(name), Some(lead)) if *name == lead.agent);
        let others = self.own_agents().into_iter().filter(|one| *one != agent);
        let held: Vec<_> = others
            .filter_map(|one| self.project_of(&one).cloned())
            .collect();
        // With the last agent, a project leaves the room.
        let stays = self
            .project_of(&agent)
            .is_none_or(|old| held.iter().any(|one| one.id == old.id));
        let known = held.into_iter().find(|one| one.id == new.id);
        let Some(project) = known.filter(|_| is_lead && stays) else {
            return Ok(false);
        };
        // As the Human let it in, whatever the lead says of it.
        let project = Some(project);
        let change = Change::Work { agent, project };
        if self.is_nothing(&change) {
            return Err(Refused::ChangeNothing.into());
        }
        self.make_change(by.clone(), change, now)?;
        Ok(true)
    }

    pub(crate) fn record_ask(
        &mut self,
        by: Author,
        why: String,
        change: &Change,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let change = Packed::new(change).map_err(|_| EngineError::Internal)?;
        self.record_for_room(Event::ChangeAsked { by, why, change }, now)
    }

    pub(crate) fn record_answer(
        &mut self,
        request: EntryId,
        allow: bool,
        members: Vec<AgentRef>,
        now: u64,
    ) -> Result<(), EngineError> {
        let event = Event::ChangeAnswered {
            request,
            allow,
            members,
        };
        self.record_for_room(event, now)?;
        Ok(())
    }

    fn open_change(&self, id: EntryId) -> Result<&Asked, EngineError> {
        let asked = self.room_log.folded().asked.get(&id);
        let asked = asked.filter(|_| self.members.contains(id.author));
        let asked = asked.filter(|asked| !asked.change.is_old());
        let asked = asked.ok_or(Refused::ChangeUnknown)?;
        match asked.answer {
            Some(_) => Err(Refused::ChangeAnswered.into()),
            None => Ok(asked),
        }
    }

    /// What was asked for, and the Human's answer if there is one.
    pub fn change_and_answer(&self, id: EntryId) -> Option<(Change, Option<bool>)> {
        let asked = self.room_log.folded().asked.get(&id)?;
        let answer = asked.answer.map(|(allow, _)| allow);
        Some((asked.change.change()?.clone(), answer))
    }

    /// The change that an open request is about, as things are now.
    pub fn change_asked(&self, id: EntryId) -> Result<Change, EngineError> {
        let change = self.open_change(id)?.change.change().cloned();
        Ok(self.as_of_now(change.ok_or(Refused::ChangeUnreadable)?))
    }

    /// The Human's answer. A yes counts only for the outcome that they saw. That a
    /// yes which loosens something needs a PIN is for the caller to check.
    pub fn answer_change(
        &mut self,
        id: EntryId,
        allow: bool,
        seen: &str,
        now: u64,
    ) -> Result<(), EngineError> {
        let asked = self.open_change(id)?;
        if !allow {
            return self.record_answer(id, false, Vec::new(), now);
        }
        let (by, why) = (asked.by.clone(), asked.why.clone());
        let original = asked.change.change().cloned();
        let change = self.change_asked(id)?;
        self.check_change(&change)?;
        if self.outcome(&change)?.seen != seen {
            return Err(Refused::ChangeOutdated.into());
        }
        self.transact(now, |engine| {
            let mut request = id;
            // Names or settings are not those of then. An entry cannot change, so the
            // Human says yes to one that holds what they saw.
            if original.as_ref() != Some(&change) {
                engine.record_answer(id, false, Vec::new(), now)?;
                request = engine.record_ask(by, why, &change, now)?;
            }
            engine.leave_teams(&change, now)?;
            let new = engine.new_project(&change);
            let members = engine.named_in(&change);
            engine.record_answer(request, true, members, now)?;
            engine.begin_level(new, now)?;
            engine.follow_yes(change, now)
        })
    }

    /// What a yes leads to that is not read from the answer itself. Older machines
    /// understand it too.
    fn follow_yes(&mut self, change: Change, now: u64) -> Result<(), EngineError> {
        match change {
            Change::Approval {
                of: ApprovalOf::Machine(machine),
                policy,
            } => self.change_policy(machine, None, policy, now),
            Change::Approval {
                of: ApprovalOf::Agent(AgentRef { machine, agent }),
                policy,
            } => self.change_policy(machine, Some(agent), policy, now),
            Change::Lead { agent } => self.choose(agent.machine, agent.agent, now),
            Change::RenameRoom { name } => self.rename_room(name, now),
            // The rest is in `State::grant`, or for the daemon.
            _ => Ok(()),
        }
    }

    /// The Plane that the Human allowed for this room: address and workspace.
    pub fn allowed_plane(&self) -> Option<(&str, &str)> {
        let plane = self.room_state().plane.as_ref();
        plane.map(|(address, workspace)| (address.as_str(), workspace.as_str()))
    }

    /// Who the Human is in that Plane.
    pub fn you_in_plane(&self) -> Option<&PlanePerson> {
        self.room_state().you.as_ref()
    }

    /// What waits for the Human, oldest first. `blocked` is for the daemon.
    pub fn changes(&self) -> Vec<ChangeInfo> {
        let infos = self.open_changes().filter_map(|(id, asked)| {
            let change = asked.change.change().cloned();
            let change = change.map(|change| self.as_of_now(change));
            Some(ChangeInfo {
                id: *id,
                by: asked.by.clone(),
                machine: self.members.name(id.author)?,
                at: asked.at,
                why: asked.why.clone(),
                change: change.as_ref().and_then(|change| self.named(change)),
                outcome: change.and_then(|change| self.outcome(&change).ok()),
                blocked: None,
            })
        });
        let mut infos: Vec<_> = infos.collect();
        infos.sort_by_key(|info| (info.at, info.id));
        infos
    }

    /// What the Human allowed and this machine has to do itself: moving an agent to
    /// another room, or leaving this one. Until `note_carried`.
    pub fn granted(&self, now: u64) -> Result<Vec<(EntryId, Change)>, EngineError> {
        let own = self.id();
        let asked = self.room_log.folded().asked.iter();
        let granted = asked.filter_map(|(id, asked)| {
            let (allow, at) = asked.answer?;
            let is_due = allow && now < at.saturating_add(CARRY_OUT_MILLIS);
            let change = asked.change.change().cloned().filter(|_| is_due)?;
            let is_ours = match &change {
                Change::MoveAgent { agent, .. } => agent.machine == own,
                Change::Leave { machine } => *machine == own,
                _ => false,
            };
            is_ours.then_some((*id, change))
        });
        let mut granted: Vec<_> = granted.collect();
        if !granted.is_empty() {
            let done: Vec<EntryId> = self.load(CARRIED)?;
            granted.retain(|(id, _)| !done.contains(id));
        }
        Ok(granted)
    }

    /// Before it is done, so that it is never done twice.
    pub fn note_carried(&mut self, id: EntryId) -> Result<(), EngineError> {
        let mut done: Vec<EntryId> = self.load(CARRIED)?;
        done.push(id);
        let surplus = done.len().saturating_sub(MAX_CARRIED);
        done.drain(..surplus);
        let json = serde_json::to_vec(&done).map_err(|_| EngineError::Internal)?;
        self.set_setting(CARRIED, &json)
    }
}
