//! Templates for teams. One gives a new team its texts, and can only wish for what
//! needs the Human: that becomes a request, whoever uses it.

use std::collections::BTreeMap;

use murmur_core::{Label, NameCheck, Named};
use murmur_proto::{
    ApprovalOf, Author, Change, EntryId, Event, MAX_TEMPLATES, Packed, Place, Refused, TeamRole,
    Template, TemplateInfo, Wishes,
};

use crate::{Engine, EngineError, members::Moment};

const BUILT_IN: [&str; 3] = [
    include_str!("../../../docs/templates/build.json"),
    include_str!("../../../docs/templates/find-out.json"),
    include_str!("../../../docs/templates/keep-running.json"),
];

fn built_in() -> impl Iterator<Item = Template> {
    // A test makes sure that all of them can be read.
    BUILT_IN.iter().filter_map(|text| Template::read(text).ok())
}

/// The latest word about each name. `None` was deleted.
#[derive(Debug, Default)]
pub(crate) struct Templates(BTreeMap<Label, (Moment, Option<Packed<Template>>)>);

impl Templates {
    /// Only for entries by a machine of this Human.
    pub(crate) fn learn(&mut self, at: Moment, name: &Label, body: Option<&Packed<Template>>) {
        if self.0.get(name).is_none_or(|(held, _)| *held < at) {
            self.0.insert(name.clone(), (at, body.cloned()));
        }
    }

    /// Those that this version understands. A changed machine can write anything, and
    /// agents would read it as the rules of their team, so it is checked as a file is.
    fn own(&self) -> impl Iterator<Item = Template> {
        let kept = self.0.iter();
        let read = kept.filter_map(|(name, (_, body))| {
            let template = Template::read(body.as_ref()?.as_str()).ok()?;
            (template.name == *name).then_some(template)
        });
        read.take(MAX_TEMPLATES)
    }

    /// Also those that a later version made, which nobody here can read.
    fn is_kept(&self, name: &Label) -> bool {
        self.0.get(name).is_some_and(|(_, body)| body.is_some())
    }
}

impl Engine {
    /// Those of the Human first, then the ones that come with murmur.
    pub fn templates(&self) -> Vec<TemplateInfo> {
        let info = |built_in| move |template| TemplateInfo { template, built_in };
        let mut all: Vec<_> = self.templates.own().map(info(false)).collect();
        let is_free =
            |template: &Template| !all.iter().any(|one| one.template.name == template.name);
        let others: Vec<_> = built_in().filter(is_free).map(info(true)).collect();
        all.extend(others);
        all
    }

    /// The texts of a team and how many have which role. Nothing else is in it: no
    /// agent, machine, project or approval setting.
    pub fn template_of(
        &self,
        team: &Label,
        name: Label,
        about: String,
    ) -> Result<Template, EngineError> {
        let settings = self
            .team_settings(team)
            .ok_or_else(|| EngineError::UnknownTeam(team.clone()))?;
        let place = |role: TeamRole| {
            let has = settings
                .members
                .iter()
                .filter(|one| one.roles.contains(&role));
            let count = u8::try_from(has.count()).unwrap_or(u8::MAX);
            (count > 0).then(|| Place {
                role,
                count,
                hint: String::new(),
            })
        };
        let roles = [TeamRole::Worker, TeamRole::Reviewer];
        let mut texts = [&settings.purpose, &settings.done, &settings.rules].into_iter();
        let is_theirs = texts.all(|one| one.text.is_empty() || one.by == Some(Author::Human));
        Ok(Template {
            murmur_template: 1,
            name,
            about,
            purpose: settings.purpose.text.clone(),
            done: settings.done.text.clone(),
            rules: settings.rules.text.clone(),
            roles: roles.into_iter().filter_map(place).collect(),
            wishes: Wishes::default(),
            by_human: is_theirs,
        })
    }

    pub fn save_template(
        &mut self,
        template: Template,
        replace: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        template.check()?;
        let name = template.name.clone();
        if built_in().any(|one| one.name == name) {
            return Err(Refused::TemplateBuiltIn(name.to_string()).into());
        }
        let body = Packed::new(&template).map_err(|_| EngineError::Internal)?;
        // What is written as a file may be a little shorter than what is kept.
        Template::read(body.as_str())?;
        let kept: Vec<_> = self.templates.0.keys().cloned().collect();
        let kept: Vec<_> = kept
            .into_iter()
            .filter(|name| self.templates.is_kept(name))
            .collect();
        if !(replace && kept.contains(&name)) {
            let check = NameCheck::new(Named::Template).taken(&kept);
            check.check(name.as_str())?;
            if kept.len() >= MAX_TEMPLATES {
                return Err(Refused::TemplatesFull(MAX_TEMPLATES).into());
            }
        }
        self.record_template(name, Some(body), now)
    }

    pub fn delete_template(&mut self, name: &Label, now: u64) -> Result<(), EngineError> {
        if self.templates.is_kept(name) {
            return self.record_template(name.clone(), None, now);
        }
        Err(match built_in().any(|one| one.name == *name) {
            true => Refused::TemplateBuiltIn(name.to_string()).into(),
            false => Refused::TemplateUnknown(name.to_string()).into(),
        })
    }

    fn record_template(
        &mut self,
        name: Label,
        body: Option<Packed<Template>>,
        now: u64,
    ) -> Result<(), EngineError> {
        let replaced = self.templates.0.get(&name).map(|(at, _)| at.0);
        self.record_over(replaced, Event::Template { name, body }, now)?;
        Ok(())
    }

    /// Creates a team with the texts of a template. Returns the requests that its
    /// wishes became. They wait even if the Human creates the team: a template is
    /// somebody else's text, and says nothing about what they want.
    pub fn use_template(
        &mut self,
        by: Author,
        team: Label,
        template: &Label,
        now: u64,
    ) -> Result<Vec<EntryId>, EngineError> {
        let mut all = self.templates().into_iter();
        let found = all.find(|info| info.template.name == *template);
        let unknown = || Refused::TemplateUnknown(template.to_string());
        let TemplateInfo { template, built_in } = found.ok_or_else(unknown)?;
        // Any agent can keep one, and its texts must not become the Human's words.
        let wrote = match by {
            Author::Human if !template.by_human && !built_in => Author::Somebody,
            _ => by.clone(),
        };
        // One that is there has texts of its own.
        let teams: Vec<_> = self.teams().into_iter().map(|team| team.name).collect();
        NameCheck::new(Named::Team)
            .taken(&teams)
            .check(team.as_str())?;
        let approval = template.wishes.approval.map(|policy| Change::Approval {
            of: ApprovalOf::Team(team.clone()),
            policy: Some(policy),
        });
        let tasks = template.wishes.tasks.then(|| Change::Tasks {
            team: team.clone(),
            on: true,
        });
        let why = format!("The template {} wishes for this.", template.name);
        self.transact(now, |engine| {
            engine.set_team_fields(wrote, team, template.patch(), now)?;
            let wishes = approval.into_iter().chain(tasks);
            wishes
                .map(|change| engine.ask_change(by.clone(), change, &why, now))
                .collect()
        })
    }
}
