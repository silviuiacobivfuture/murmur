//! A board in memory. It refuses what the real one refuses.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Mutex, MutexGuard, PoisonError},
};

use super::{Allowed, Board, BoardError, Lists, check_new, differs};
use crate::{
    Change, Changes, Comment, Created, External, Id, Label, Module, Moment, NewModule, NewWorkItem,
    PlaneError, Project, Relation, RelationKind, RichText, Role, Watch, WorkItem, WorkItemChange,
    Written,
};

#[derive(Default)]
struct World {
    lists: BTreeMap<Id, Lists>,
    items: BTreeMap<Id, WorkItem>,
    comments: Vec<(Id, Comment)>,
    modules: Vec<(Id, Id)>,
    /// Each comes after the second one.
    after: Vec<(Id, Id)>,
    next: u64,
    faults: VecDeque<PlaneError>,
    writes: usize,
}

/// Plane as tests need it. Its clock moves by a second with each change.
pub struct FalseBoard {
    allowed: Allowed,
    world: Mutex<World>,
}

impl World {
    fn tick(&mut self) -> Moment {
        self.next += 1;
        let seconds = i64::try_from(self.next).unwrap_or(i64::MAX / 2_000_000);
        Moment::from_micros((1_800_000_000 + seconds) * 1_000_000)
    }

    fn id(&mut self) -> Result<Id, BoardError> {
        self.next += 1;
        Ok(format!("00000000-0000-4000-9000-{:012}", self.next).parse()?)
    }

    fn found(&self, project: Id, item: Id) -> Result<WorkItem, BoardError> {
        let found = self.items.get(&item).filter(|one| one.project == project);
        Ok(found
            .cloned()
            .ok_or(PlaneError::NotFound("this work item"))?)
    }

    fn change(&mut self, item: &mut WorkItem, new: &WorkItemChange) {
        fn set<T: Clone>(old: &mut T, new: Option<&T>) {
            if let Some(new) = new {
                old.clone_from(new);
            }
        }
        fn turn<T: Copy>(old: &mut Option<T>, new: Change<T>) {
            match new {
                Change::Keep => {}
                Change::Clear => *old = None,
                Change::To(new) => *old = Some(new),
            }
        }
        set(&mut item.title, new.title.as_ref());
        let text = new.description.clone().map(RichText::new);
        set(&mut item.description, text.as_ref());
        if new.state.is_some() {
            item.state = new.state;
        }
        set(&mut item.priority, new.priority.as_ref());
        set(&mut item.assignees, new.assignees.as_ref());
        set(&mut item.labels, new.labels.as_ref());
        turn(&mut item.parent, new.parent);
        turn(&mut item.start, new.start);
        turn(&mut item.target, new.target);
        turn(&mut item.estimate, new.estimate);
        item.updated = self.tick();
        self.items.insert(item.id, item.clone());
    }
}

fn written(item: WorkItem) -> Written {
    Written {
        item,
        not_assigned: Vec::new(),
        not_labelled: Vec::new(),
    }
}

impl FalseBoard {
    /// With these projects and what is in their lists.
    pub fn new(projects: impl IntoIterator<Item = (Id, Lists)>) -> Self {
        let lists: BTreeMap<_, _> = projects.into_iter().collect();
        Self {
            allowed: Allowed(lists.keys().copied().collect()),
            world: Mutex::new(World {
                lists,
                ..World::default()
            }),
        }
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next call that would reach the server ends with this. Several queue up.
    pub fn fail(&self, error: PlaneError) {
        self.world().faults.push_back(error);
    }

    /// Changes a work item as somebody in Plane would.
    pub fn edit(&self, item: Id, new: &WorkItemChange) {
        let mut world = self.world();
        if let Some(mut found) = world.items.get(&item).cloned() {
            world.change(&mut found, new);
        }
    }

    /// Deletes or archives a work item, as somebody in Plane would.
    pub fn remove(&self, item: Id) {
        self.world().items.remove(&item);
    }

    pub fn items(&self) -> Vec<WorkItem> {
        self.world().items.values().cloned().collect()
    }

    pub fn comments(&self, item: Id) -> Vec<Comment> {
        let world = self.world();
        let of_item = world.comments.iter().filter(|(_, one)| one.item == item);
        of_item.map(|(_, comment)| comment.clone()).collect()
    }

    /// How often something was written.
    pub fn writes(&self) -> usize {
        self.world().writes
    }

    /// Everything goes through here, as in the real one.
    fn at(&self, project: Id) -> Result<MutexGuard<'_, World>, BoardError> {
        self.allowed.check(project)?;
        let mut world = self.world();
        match world.faults.pop_front() {
            Some(fault) => Err(fault.into()),
            None => Ok(world),
        }
    }
}

impl Board for FalseBoard {
    fn lists(&self, project: &Project) -> Result<Lists, BoardError> {
        Ok(self
            .at(project.id)?
            .lists
            .get(&project.id)
            .cloned()
            .unwrap_or_default())
    }

    fn changes(&self, project: Id, since: &Watch) -> Result<Changes, BoardError> {
        let world = self.at(project)?;
        let here = world.items.values().filter(|item| item.project == project);
        let here: Vec<_> = here.cloned().collect();
        Ok(since.compare(here))
    }

    fn item(&self, project: Id, item: Id) -> Result<WorkItem, BoardError> {
        self.at(project)?.found(project, item)
    }

    fn create(&self, project: Id, new: &NewWorkItem) -> Result<Created<Written>, BoardError> {
        let mut world = self.at(project)?;
        check_new(new)?;
        let here = world.items.values().filter(|item| item.project == project);
        if let Some(there) = here.clone().find(|item| item.external == new.external) {
            return Ok(Created {
                value: written(there.clone()),
                is_new: false,
            });
        }
        let number = here.map(|item| item.number).max().unwrap_or(0) + 1;
        let states = world.lists.get(&project).map(|lists| &lists.states);
        let usual = states.and_then(|states| states.iter().find(|state| state.is_default));
        let state = new.state.or(usual.map(|state| state.id));
        let (id, created) = (world.id()?, world.tick());
        let item = WorkItem {
            id,
            project,
            number,
            title: new.title.clone(),
            description: RichText::new(new.description.clone().unwrap_or_default()),
            state,
            priority: new.priority,
            assignees: new.assignees.clone(),
            labels: new.labels.clone(),
            parent: new.parent,
            start: new.start,
            target: new.target,
            estimate: new.estimate,
            external: new.external.clone(),
            is_archived: false,
            created_by: None,
            updated_by: None,
            created,
            updated: created,
            completed: None,
        };
        world.writes += 1;
        world.items.insert(id, item.clone());
        Ok(Created {
            value: written(item),
            is_new: true,
        })
    }

    fn update(
        &self,
        project: Id,
        expected: &WorkItem,
        new: &WorkItemChange,
    ) -> Result<Written, BoardError> {
        let mut world = self.at(project)?;
        let mut now = world.found(project, expected.id)?;
        let what = differs(expected, &now);
        if !what.is_empty() {
            let now = now.into();
            return Err(BoardError::Changed { now, what });
        }
        world.writes += 1;
        world.change(&mut now, new);
        Ok(written(now))
    }

    fn has_comment(&self, project: Id, item: Id, external: &External) -> Result<bool, BoardError> {
        let world = self.at(project)?;
        let mut all = world.comments.iter().filter(|(_, one)| one.item == item);
        Ok(all.any(|(_, one)| one.external.as_ref() == Some(external)))
    }

    fn comment(
        &self,
        project: Id,
        item: Id,
        html: &str,
        external: &External,
    ) -> Result<Created<Comment>, BoardError> {
        let mut world = self.at(project)?;
        world.found(project, item)?;
        let is_same =
            |(at, one): &&(Id, Comment)| *at == project && one.external.as_ref() == Some(external);
        if let Some((_, there)) = world.comments.iter().find(is_same) {
            return Ok(Created {
                value: there.clone(),
                is_new: false,
            });
        }
        let (id, created) = (world.id()?, world.tick());
        let comment = Comment {
            id,
            item,
            text: RichText::new(html.into()),
            author: None,
            external: Some(external.clone()),
            created,
            updated: created,
        };
        world.writes += 1;
        world.comments.push((project, comment.clone()));
        Ok(Created {
            value: comment,
            is_new: true,
        })
    }

    fn label(&self, project: Id, name: &str, color: &str) -> Result<Label, BoardError> {
        let mut world = self.at(project)?;
        let id = world.id()?;
        let lists = world.lists.entry(project).or_default();
        if let Some(there) = lists.labels.iter().find(|label| label.name == name) {
            return Ok(there.clone());
        }
        let label = Label {
            id,
            name: name.into(),
            color: color.into(),
        };
        lists.labels.push(label.clone());
        world.writes += 1;
        Ok(label)
    }

    fn add_to_module(&self, project: Id, module: Id, items: &[Id]) -> Result<(), BoardError> {
        let mut world = self.at(project)?;
        for item in items {
            world.found(project, *item)?;
        }
        world.writes += 1;
        world
            .modules
            .extend(items.iter().map(|item| (module, *item)));
        Ok(())
    }

    fn module(&self, project: Id, new: &NewModule) -> Result<Created<Module>, BoardError> {
        let mut world = self.at(project)?;
        let id = world.id()?;
        let lists = world.lists.entry(project).or_default();
        if let Some(there) = lists.modules.iter().find(|module| module.name == new.name) {
            return Ok(Created {
                value: there.clone(),
                is_new: false,
            });
        }
        let value = Module {
            id,
            name: new.name.clone(),
            description: String::new(),
            status: new.status.into(),
            lead: None,
            start: None,
            target: new.target,
            external: Some(new.external.clone()),
        };
        lists.modules.push(value.clone());
        world.writes += 1;
        Ok(Created {
            value,
            is_new: true,
        })
    }

    fn set_module_status(
        &self,
        project: Id,
        module: Id,
        status: &str,
    ) -> Result<Module, BoardError> {
        let mut world = self.at(project)?;
        world.writes += 1;
        let lists = world.lists.entry(project).or_default();
        let found = lists.modules.iter_mut().find(|one| one.id == module);
        let found = found.ok_or(PlaneError::NotFound("this module"))?;
        found.status = status.into();
        Ok(found.clone())
    }

    fn comes_after(&self, project: Id, item: Id, first: &[Id]) -> Result<(), BoardError> {
        let mut world = self.at(project)?;
        world.found(project, item)?;
        world.writes += 1;
        world.after.extend(first.iter().map(|first| (item, *first)));
        Ok(())
    }

    fn relations(&self, project: Id, item: Id) -> Result<Vec<Relation>, BoardError> {
        let world = self.at(project)?;
        let relation = |(kind, item)| Relation {
            kind,
            item,
            project,
        };
        let of_item = world.after.iter().filter_map(|(after, first)| {
            if *after == item {
                return Some((RelationKind::BlockedBy, *first));
            }
            (*first == item).then_some((RelationKind::Blocking, *after))
        });
        Ok(of_item.map(relation).collect())
    }

    fn about(&self, project: Id) -> Result<Project, BoardError> {
        drop(self.at(project)?);
        Ok(Project {
            id: project,
            name: "Test".into(),
            key: "TEST".into(),
            description: String::new(),
            is_member: true,
            role: Some(Role::Member),
            is_public: false,
            is_archived: false,
            has_modules: true,
            has_cycles: false,
            estimate: None,
        })
    }

    fn module_items(&self, project: Id, module: Id) -> Result<Vec<Id>, BoardError> {
        let world = self.at(project)?;
        let of_module = world.modules.iter().filter(|(at, _)| *at == module);
        Ok(of_module.map(|(_, item)| *item).collect())
    }
}
