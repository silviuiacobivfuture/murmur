//! Removes an agent from the room. If it leads, the Human says in the same step who does
//! that next. A lead that is only gone is for `follow`.

use murmur_core::Address;
use murmur_engine::EngineError;
use murmur_proto::{NamedChange, NextLead};

use crate::{
    DaemonError,
    changes::{author, check_yes},
    clients::By,
    hub::{Hub, now},
};

pub(crate) fn dismiss(
    hub: &Hub,
    agent: &Address,
    next: Option<NextLead>,
    by: &By,
) -> Result<(), DaemonError> {
    hub.update(|engine| {
        // Another one may lead by now, and then nobody has to follow this one.
        let next = next.filter(|_| engine.lead().as_ref() == Some(agent));
        match next {
            Some(NextLead::Agent(next)) => {
                if next == *agent {
                    return Err(EngineError::UnknownAgent(next).into());
                }
                // All is checked before anything changes, so nobody is removed for nothing.
                let change = engine.meant(NamedChange::Lead { agent: next })?;
                check_yes(engine, by, &engine.preview(&change)?)?;
                engine.replace_lead(agent, change, author(by), now())?;
            }
            Some(NextLead::Nobody) => {
                engine.dismiss_agent(agent, now())?;
                engine.wait_for_lead(now())?;
            }
            None => engine.dismiss_agent(agent, now())?,
        }
        Ok::<_, DaemonError>(())
    })
}
