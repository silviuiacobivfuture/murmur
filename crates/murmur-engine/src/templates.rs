//! Templates for rooms. One gives a room its texts, and can only wish for what
//! needs the Human: that becomes a request, whoever uses it.

use std::collections::BTreeMap;

use murmur_core::{Label, NameCheck, Named};
use murmur_proto::{
    ApprovalOf, Author, Change, EntryId, Event, Finisher, LimitOf, MAX_ROOM_CHANGES, MAX_TEMPLATES,
    Packed, Place, Refused, Template, TemplateInfo, Tune, Wishes, WorkRole,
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
    /// agents would read it as the rules of their room, so it is checked as a file is.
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

    /// The texts of the room, how many have which role, and its settings as wishes. Nothing
    /// that names somebody is in it: no agent, machine, project or limit of one agent.
    pub fn template_of(&self, name: Label, about: String) -> Template {
        let settings = self.room_settings();
        let place = |role: WorkRole| {
            let has = settings
                .agents
                .iter()
                .filter(|one| one.roles.contains(&role));
            let count = u8::try_from(has.count()).unwrap_or(u8::MAX);
            (count > 0).then(|| Place {
                role,
                count,
                hint: String::new(),
            })
        };
        let mut texts = [&settings.purpose, &settings.done, &settings.rules].into_iter();
        let is_theirs = texts.all(|one| one.text.is_empty() || one.by == Some(Author::Human));
        Template {
            murmur_template: 2,
            name,
            about,
            purpose: settings.purpose.text.clone(),
            done: settings.done.text.clone(),
            rules: settings.rules.text.clone(),
            roles: WorkRole::ALL.into_iter().filter_map(place).collect(),
            wishes: self.wishes_of_now(),
            by_human: is_theirs,
        }
        .formed()
    }

    /// How the room works now, as far as it makes sense in another one. A rule that ends by
    /// itself is no wish for a room that lasts.
    fn wishes_of_now(&self) -> Wishes {
        let state = self.room_state();
        let bounds = &state.bounds;
        let is_timed = |id: EntryId| bounds.timed.iter().any(|held| held.rule.id == id);
        let approval = state.in_force().filter(|setting| !is_timed(setting.id));
        let projects = self.projects();
        let mut levels = projects.iter().map(|one| state.level_of(&one.id));
        let first = levels.next().or_else(|| bounds.first_level.clone());
        // Several projects with other levels wish for none.
        let level = first.filter(|first| levels.all(|one| one == *first));
        let limits = bounds.limits_of(&LimitOf::Room);
        Wishes {
            approval: approval.and_then(|setting| setting.policy),
            tasks: state.tasks,
            finisher: (state.finisher != Finisher::default()).then_some(state.finisher),
            lead_begins: state.lead_begins,
            level,
            limits: limits.map(|(limits, _)| limits).unwrap_or_default(),
            start: Tune::default(),
        }
    }

    /// The requests for what a template wishes. An agent cannot ask for limits.
    fn wished(&self, wishes: &Wishes, by: &Author, now: u64) -> Vec<Change> {
        let level = wishes.level.as_ref();
        let of_projects = self.projects().into_iter().filter_map(|one| {
            Some(Change::Level {
                project: one.id,
                key: one.key,
                level: level?.clone(),
                first: false,
            })
        });
        let has_limits = *by == Author::Human && !wishes.limits.is_empty();
        let changes = [
            wishes.approval.map(|policy| Change::Approval {
                of: ApprovalOf::Room,
                policy: Some(policy),
            }),
            wishes.tasks.then_some(Change::RoomTasks { on: true }),
            wishes
                .finisher
                .map(|finisher| Change::RoomFinisher { finisher }),
            wishes
                .lead_begins
                .then_some(Change::RoomLeadBegins { allowed: true }),
            level.map(|level| Change::FirstLevel {
                level: level.clone(),
            }),
            has_limits.then_some(Change::Limit {
                of: LimitOf::Room,
                limits: wishes.limits,
                at: now,
            }),
            (!wishes.start.is_empty()).then(|| Change::StartModel {
                tune: wishes.start.clone(),
            }),
        ];
        changes.into_iter().flatten().chain(of_projects).collect()
    }

    pub fn save_template(
        &mut self,
        template: Template,
        replace: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let template = template.formed();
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

    /// Gives a new room a template of another one, and keeps it there. Whose words its texts
    /// are stays as it was in the other room.
    pub fn begin_with(
        &mut self,
        by: Author,
        template: Template,
        now: u64,
    ) -> Result<Vec<EntryId>, EngineError> {
        let name = template.name.clone();
        if !built_in().any(|one| one.name == name) {
            self.save_template(template, true, now)?;
        }
        self.use_template(by, &name, now)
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

    /// Gives the room the texts of a template. Returns the requests that its wishes
    /// became. They wait even if the Human uses it: a template is somebody else's text,
    /// and says nothing about what they want.
    pub fn use_template(
        &mut self,
        by: Author,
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
        let why = format!("The template {} wishes for this.", template.name);
        self.transact(now, |engine| {
            engine.set_room(wrote, template.patch(), now)?;
            let wishes = engine.wished(&template.wishes, &by, now);
            let mut asked = Vec::new();
            for change in wishes {
                // It can be so already.
                if !engine.is_nothing(&change) {
                    asked.push(engine.ask_one(
                        by.clone(),
                        change,
                        (&why, MAX_ROOM_CHANGES),
                        now,
                    )?);
                }
            }
            Ok(asked)
        })
    }
}
