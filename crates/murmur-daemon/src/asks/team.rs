//! Teams: their texts, templates, and which approval setting counts.

use murmur_proto::{Change, Reply, TeamAsk, Template, TemplateFrom};

use crate::{
    DaemonError, changes,
    clients::By,
    house::House,
    hub::{Hub, now},
};

pub(super) async fn handle(
    house: &House,
    hub: &Hub,
    ask: TeamAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        TeamAsk::Why { from, to } => {
            let verdict = hub.with(|active| active.engine.why(&from, &to))?;
            Ok(Reply::Why(verdict))
        }
        TeamAsk::Templates => Ok(Reply::Templates {
            templates: hub.with(|active| Ok::<_, DaemonError>(active.engine.templates()))?,
        }),
        TeamAsk::Change {
            from,
            team,
            patch,
            why,
        } => {
            let change = Change::Team { team, patch };
            changes::ask(house, hub, changes::sender(from, by), change, &why)
        }
        TeamAsk::FromTemplate {
            from,
            team,
            template,
        } => {
            let by = changes::sender(from, by);
            let wishes = hub.update(|engine| {
                let ids = engine.use_template(by, team, &template, now())?;
                // They come together. The first one stands for all.
                let first = ids.first().map(|id| changes::info(hub, engine, *id));
                first.transpose()
            })?;
            Ok(wishes.map_or(Reply::Done, |change| Reply::ChangeWaits { change }))
        }
        TeamAsk::SaveTemplate { from, replace } => {
            hub.update(|engine| {
                let mut template = match from {
                    TemplateFrom::File(template) => Template {
                        by_human: true,
                        ..template
                    },
                    TemplateFrom::Team { team, name, about } => {
                        engine.template_of(&team, name, about)?
                    }
                };
                template.by_human &= by.is_proven;
                engine.save_template(template, replace, now())
            })?;
            Ok(Reply::Done)
        }
        TeamAsk::DeleteTemplate { name } => {
            hub.update(|engine| engine.delete_template(&name, now()))?;
            Ok(Reply::Done)
        }
    }
}
