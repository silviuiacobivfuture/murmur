//! How a room works: its texts, templates, and which approval setting counts.

use murmur_engine::EngineError;
use murmur_proto::{Reply, RoomAsk, Sender, Template, TemplateFrom};

use crate::{
    DaemonError, changes,
    clients::By,
    contexts,
    hub::{Hub, now},
    tasks,
};

pub(super) fn handle(hub: &Hub, ask: RoomAsk, by: &By) -> Result<Reply, DaemonError> {
    match ask {
        RoomAsk::Why { from, to } => {
            let verdict = hub.with(|active| active.engine.why(&from, &to))?;
            Ok(Reply::Why(verdict))
        }
        RoomAsk::LeadNotes { from, text } => {
            let notes = hub.update(|engine| {
                if let Some(text) = text {
                    let Sender::Agent(agent) = &from else {
                        return Err(EngineError::NotEnabled);
                    };
                    let claude = engine.session_named(agent).ok_or(EngineError::NotEnabled)?;
                    engine.write_lead_notes(&claude, &text, now())?;
                }
                Ok(engine.lead_notes())
            })?;
            Ok(Reply::LeadNotes { notes })
        }
        RoomAsk::Templates => Ok(Reply::Templates {
            templates: hub.with(|active| Ok::<_, DaemonError>(active.engine.templates()))?,
        }),
        RoomAsk::Change { from, patch } => {
            let reads = by.reads;
            let by = changes::sender(from, by);
            let asked = hub.update(|engine| {
                let mut patch = patch.map(|agent| tasks::agent_ref(engine, &agent))?;
                // Only an accepted proposal says this.
                patch.from = None;
                engine.set_room(by, patch, now())
            })?;
            // Older clients expect no more.
            contexts::waits(hub, asked.filter(|_| reads >= 3))
        }
        RoomAsk::UseTemplate { from, template } => {
            let by = changes::sender(from, by);
            let wishes = hub.update(|engine| {
                let ids = engine.use_template(by, &template, now())?;
                // They come together. The first one stands for all.
                let first = ids.first().map(|id| changes::info(hub, engine, *id));
                first.transpose()
            })?;
            Ok(wishes.map_or(Reply::Done, |change| Reply::ChangeWaits { change }))
        }
        RoomAsk::SaveTemplate { from, replace } => {
            hub.update(|engine| {
                let mut template = match from {
                    TemplateFrom::File(template) => Template {
                        by_human: true,
                        ..template
                    },
                    TemplateFrom::Room { name, about } => engine.template_of(name, about),
                };
                template.by_human &= by.is_proven;
                engine.save_template(template, replace, now())
            })?;
            Ok(Reply::Done)
        }
        RoomAsk::DeleteTemplate { name } => {
            hub.update(|engine| engine.delete_template(&name, now()))?;
            Ok(Reply::Done)
        }
    }
}
