//! The tools for templates: reading them, and giving the room the texts of one.
//! Keeping and deleting them is left to the Human.

use murmur_core::Label;
use murmur_proto::{Refused, Reply, Request, RoomAsk, Sender, TemplateInfo};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

use crate::{
    AgentError, frame,
    room_tools::{approval, waits},
    text,
    tools::Caller,
};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TemplatesArguments {
    /// Show this one in full, such as build
    #[serde(default)]
    template: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TemplateUseArguments {
    /// Its name, such as build
    template: String,
}

impl Caller<'_> {
    pub(crate) async fn templates(
        &mut self,
        asked: TemplatesArguments,
    ) -> Result<String, AgentError> {
        self.identify().await?;
        let request = Request::Room(RoomAsk::Templates);
        let Reply::Templates { templates } = self.client.request(&request).await? else {
            return Err(AgentError::UnexpectedReply);
        };
        let Some(typed) = asked.template else {
            let lines = templates.iter().map(|one| {
                let about = text::quoted(&one.template.about, 300);
                format!("  {} ({}): {about}\n", one.template.name, origin(one))
            });
            return Ok(format!("Templates\n{}", lines.collect::<String>()));
        };
        let name = typed.trim();
        let mut all = templates.iter();
        let found = all.find(|one| one.template.name.as_str() == name);
        let found = found.ok_or_else(|| Refused::TemplateUnknown(text::line(name, 40)))?;
        Ok(template(found))
    }

    pub(crate) async fn template_use(
        &mut self,
        asked: TemplateUseArguments,
    ) -> Result<String, AgentError> {
        let template: Label = asked.template.trim().parse()?;
        let from = Sender::Agent(self.identify().await?.address.agent);
        let request = Request::Room(RoomAsk::UseTemplate { from, template });
        let done = "The room has the texts of the template now, marked as yours.";
        match self.client.request(&request).await? {
            Reply::Done => Ok(format!("{done}\n")),
            Reply::ChangeWaits { change } => Ok(format!(
                "{done} What else it wishes for has not changed yet: {}",
                waits(&change)
            )),
            _ => Err(AgentError::UnexpectedReply),
        }
    }
}

fn origin(info: &TemplateInfo) -> &'static str {
    match (info.built_in, info.template.by_human) {
        (true, _) => "comes with murmur",
        (false, true) => "saved by the Human",
        (false, false) => "not proven to be from the Human",
    }
}

fn template(info: &TemplateInfo) -> String {
    let one = &info.template;
    let mut out = format!("Template {}, {}\n", one.name, origin(info));
    for (name, said) in [
        ("About", &one.about),
        ("Purpose", &one.purpose),
        ("Done means", &one.done),
        ("Rules", &one.rules),
    ] {
        if !said.trim().is_empty() {
            let shown = text::block(said, frame::TOOL_BUDGET / 4);
            out += &format!("{name}:\n{}\n", shown.text);
        }
    }
    for place in &one.roles {
        let hint = text::quoted(&place.hint, 300);
        out += &format!(
            "Of use: {} with the role {}, {hint}\n",
            place.count,
            place.role.word()
        );
    }
    if let Some(policy) = one.wishes.approval {
        out += &format!("It wishes for the approval setting {}.\n", approval(policy));
    }
    if one.wishes.tasks {
        out += "It wishes for tasks.\n";
    }
    out
}
