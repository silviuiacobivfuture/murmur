//! Which Claudes of this machine could become agents of a room.

use murmur_proto::{ElsewhereAgent, Failure, FoundClaude, Reply};

use crate::{
    DaemonError,
    house::House,
    hub::Hub,
    start::{self, Open},
};

/// Those that are open in Claude Code, and the agents of the other rooms here. If
/// Claude Code does not answer, the agents are still offered, with the reason.
pub(crate) async fn find(house: &House, hub: &Hub) -> Result<Reply, DaemonError> {
    let opened = match &house.find_claude {
        Some(find) => start::open_ones(find).await,
        None => Ok(Vec::new()),
    };
    let (opened, failure) = match opened {
        Ok(opened) => (opened, None),
        Err(error) => (Vec::new(), Some(Failure::from(&error))),
    };
    let own = hub.room_id().ok_or(DaemonError::NoRoom)?;
    let mut claudes: Vec<FoundClaude> = opened.into_iter().map(found).collect();
    for room in house.rooms() {
        let Some((id, name)) = room.hub.room() else {
            continue;
        };
        let agents = room.hub.with(|active| {
            let engine = &active.engine;
            let lead = engine.last_lead();
            let with_session = |info: murmur_proto::AgentInfo| {
                let leads = lead
                    .as_ref()
                    .is_some_and(|lead| lead.agent == info.name && lead.machine == engine.id());
                Some((engine.session_named(&info.name)?, info, leads))
            };
            let agents = engine.agents().into_iter().filter_map(with_session);
            Ok::<_, DaemonError>(agents.collect::<Vec<_>>())
        })?;
        for (session, info, leads) in agents {
            if id == own {
                claudes.retain(|claude| claude.claude_session != session);
                continue;
            }
            let agent = Some(ElsewhereAgent {
                name: info.name,
                room: name.clone(),
                leads,
            });
            match claudes.iter_mut().find(|one| one.claude_session == session) {
                Some(claude) => claude.agent = agent,
                None => claudes.push(FoundClaude {
                    claude_session: session,
                    title: info.title,
                    folder: info.folder,
                    is_open: false,
                    agent,
                }),
            }
        }
    }
    // The free ones first, since taking them changes nothing elsewhere.
    claudes.sort_by(|a, b| {
        let order = |claude: &FoundClaude| (claude.agent.is_some(), !claude.is_open);
        (order(a), &a.folder, &a.title).cmp(&(order(b), &b.folder, &b.title))
    });
    Ok(Reply::Claudes { claudes, failure })
}

fn found(open: Open) -> FoundClaude {
    FoundClaude {
        claude_session: open.claude_session,
        title: open.title,
        folder: open.folder,
        is_open: true,
        agent: None,
    }
}
