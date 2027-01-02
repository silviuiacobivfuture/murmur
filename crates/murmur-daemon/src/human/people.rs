//! What this Human and other people of the room write to each other. Nothing of it is for
//! agents, and they can do none of it.

use std::{collections::BTreeSet, sync::Arc};

use murmur_core::MachineId;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Activity, HumanId, PERSON_LINES, PeopleAsk, PeopleReply, Reply, ShareLevel};

use crate::{
    DaemonError, LoginError, around,
    clients::By,
    files,
    house::{House, Room},
    hub::{Active, Hub, now},
    requests::After,
};

pub(crate) async fn people(
    house: &House,
    room: &Arc<Room>,
    ask: PeopleAsk,
    by: &By,
) -> Result<(Reply, After), DaemonError> {
    // The rule of each says the same. What people write must not depend on one table.
    if by.is_agent {
        return Err(LoginError::Agent.into());
    }
    let hub = &room.hub;
    let reply = match ask {
        PeopleAsk::Around(ask) => return around::handle(house, room, ask, by).await,
        PeopleAsk::Talk {
            with,
            before,
            limit,
        } => {
            let limit = limit.clamp(1, PERSON_LINES).into();
            let page = hub.with(|active| active.engine.person_page(&with, before, limit));
            let (lines, more) = page?;
            Reply::People(PeopleReply::Talk { lines, more })
        }
        PeopleAsk::Write {
            to,
            text,
            files,
            reply_to,
        } => {
            // Before its files are copied.
            hub.with(|active| active.engine.human_named(&to))?;
            let files = files::import(&*hub.blobs()?, &files)?;
            let id = hub.update(|engine| engine.tell_person(&to, text, files, reply_to, now()))?;
            hub.tell(Activity::HistoryChanged);
            Reply::People(PeopleReply::Written { id })
        }
        PeopleAsk::Seen { with } => {
            // Without news there is no change that would make each screen look again.
            let has_news = hub.with(|active| {
                let engine = &active.engine;
                let who = engine.human_named(&with)?;
                let chats = engine.person_chats(now());
                Ok::<_, EngineError>(chats.get(&who).is_some_and(|chat| chat.unread > 0))
            })?;
            if has_news {
                hub.update(|engine| engine.read_person(&with, now()))?;
            }
            Reply::Done
        }
        PeopleAsk::Block { who, blocked } => {
            hub.update(|engine| engine.block_person(&who, blocked, now()))?;
            hub.tell(Activity::HistoryChanged);
            Reply::Done
        }
        PeopleAsk::Wishes => {
            let list = |active: &mut Active| Ok::<_, DaemonError>(active.engine.wish_list(now()));
            Reply::People(PeopleReply::Wishes(hub.with(list)?))
        }
        PeopleAsk::AskAgent { of, why, millis } => {
            hub.update(|engine| engine.ask_for_agent(&of, &why, millis, now()))?;
            hub.tell(Activity::StatusChanged);
            Reply::Done
        }
        PeopleAsk::Lend {
            wish,
            agent,
            level,
            millis,
            trusted,
        } => {
            let until = millis.map(|millis| now().saturating_add(millis));
            // Only with full access there is something to trust them with.
            let trusted = match level {
                ShareLevel::Full => trusted.into_iter().collect(),
                ShareLevel::View | ShareLevel::Answer => BTreeSet::new(),
            };
            hub.update(|engine| engine.lend(wish, &agent, (level, until), trusted, now()))?;
            hub.tell(Activity::StatusChanged);
            Reply::Done
        }
        PeopleAsk::Refuse { wish, why } => {
            hub.update(|engine| engine.refuse_wish(wish, &why, now()))?;
            hub.tell(Activity::StatusChanged);
            Reply::Done
        }
        PeopleAsk::End { wish } => {
            hub.update(|engine| engine.end_agent_wish(wish, now()))?;
            hub.tell(Activity::StatusChanged);
            Reply::Done
        }
    };
    Ok((reply, After::Nothing))
}

/// Whether murmur is known to be too old, on all their machines, to show what is written
/// to them. They see it after the update.
pub(crate) fn is_outdated(hub: &Hub, engine: &Engine, human: Option<HumanId>) -> bool {
    let machines = engine.machines().into_iter().map(|(id, _)| id);
    let theirs: Vec<MachineId> = machines
        .filter(|id| engine.human_of(*id) == human)
        .collect();
    let knows = |id: &MachineId| hub.fleet.of(*id).is_none_or(|facts| facts.people);
    !theirs.is_empty() && !theirs.iter().any(knows)
}
