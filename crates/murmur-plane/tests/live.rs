//! Against a real Plane, for whoever has one:
//!
//! ```sh
//! MURMUR_PLANE_URL=https://plane.example.com MURMUR_PLANE_KEY=... \
//! MURMUR_PLANE_WORKSPACE=my-team MURMUR_PLANE_PROJECT=<ID of a project for tests> \
//! cargo test -p murmur-plane --test live -- --ignored --nocapture
//! ```
//!
//! `MURMUR_PLANE_CA` can name the certificate of an own authority. Everything it
//! creates is in that project and is deleted at the end, also if something fails.
//! With `MURMUR_PLANE_MODULE` it also tries a module. It needs about 40 requests.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    env, fs,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use murmur_core::render;
use murmur_plane::{
    Address, ApiKey, Change, CommentChange, External, Id, InProject, Limits, NewWorkItem, Plane,
    Priority, RelationKind, Watch, WorkItemChange,
};

/// Deletes what was made, whatever happens.
struct Made {
    project: InProject,
    items: Vec<Id>,
    labels: Vec<Id>,
}

impl Drop for Made {
    fn drop(&mut self) {
        for item in &self.items {
            if let Err(error) = self.project.delete_item(*item) {
                eprintln!("work item {item} is left: {}", render(&error));
            }
        }
        for label in &self.labels {
            if let Err(error) = self.project.delete_label(*label) {
                eprintln!("label {label} is left: {}", render(&error));
            }
        }
    }
}

fn setting(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}

#[test]
#[ignore = "needs a real Plane, see the top of this file"]
fn a_real_plane_does_what_is_expected() {
    let address = Address::parse(&setting("MURMUR_PLANE_URL")).unwrap();
    let key = ApiKey::new(&setting("MURMUR_PLANE_KEY")).unwrap();
    let authority = env::var("MURMUR_PLANE_CA")
        .ok()
        .map(|path| fs::read(path).unwrap());
    let plane = Plane::with(address, key, authority.as_deref(), Limits::default()).unwrap();
    let server = plane.check().unwrap();
    println!("{:?} {:?} {:?}", server.api, server.edition, server.version);
    let workspace = plane.workspace(&setting("MURMUR_PLANE_WORKSPACE")).unwrap();
    workspace.check().unwrap();
    let project: Id = setting("MURMUR_PLANE_PROJECT").parse().unwrap();
    let project = workspace.project(project);
    let about = project.about().unwrap();
    assert!(about.is_member && !about.is_archived);
    assert!(
        workspace
            .projects()
            .unwrap()
            .iter()
            .any(|one| one.id == about.id)
    );

    let members = project.members().unwrap();
    let me = members
        .iter()
        .find(|one| one.user.id == server.me.id)
        .unwrap();
    assert!(me.is_assignable());
    let states = project.states().unwrap();
    project.modules().unwrap();
    project.cycles().unwrap();

    let mut made = Made {
        project: project.clone(),
        items: Vec::new(),
        labels: Vec::new(),
    };
    let run = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let label = project
        .create_label(&format!("murmur-{run}"), "#3f76ff")
        .unwrap();
    made.labels.push(label.value.id);
    assert!(label.is_new);
    assert!(
        !project
            .create_label(&label.value.name, "#3f76ff")
            .unwrap()
            .is_new
    );

    let watch = catch_up(&project, &Watch::new());
    let new = NewWorkItem {
        title: format!("murmur test {run}"),
        description: Some("<p>One <strong>two</strong></p><ul><li>three</li></ul>".into()),
        priority: Priority::Low,
        assignees: vec![me.user.id],
        labels: vec![label.value.id],
        target: Some("2030-01-31".parse().unwrap()),
        external: Some(External {
            source: "murmur-test".into(),
            id: run.to_string(),
        }),
        ..NewWorkItem::default()
    };
    let first = project.create_item(&new).unwrap();
    let item = first.value.item.clone();
    made.items.push(item.id);
    assert!(first.is_new && first.value.not_assigned.is_empty());
    assert!(first.value.not_labelled.is_empty());
    assert_eq!(item.description.text, "One two\n- three");
    let again = project.create_item(&new).unwrap();
    assert_eq!((again.is_new, again.value.item.id), (false, item.id));
    let name = format!("{}-{}", about.key, item.number);
    assert_eq!(workspace.item(&name).unwrap().id, item.id);

    let child = NewWorkItem {
        title: format!("murmur test {run}, part"),
        parent: Some(item.id),
        ..NewWorkItem::default()
    };
    let child = project.create_item(&child).unwrap().value.item;
    made.items.push(child.id);
    assert_eq!(child.parent, Some(item.id));
    let change = WorkItemChange {
        state: states.last().map(|state| state.id),
        parent: Change::Clear,
        ..WorkItemChange::default()
    };
    let changed = project.change_item(child.id, &change).unwrap().item;
    assert_eq!((changed.parent, changed.state), (None, change.state));

    project
        .relate(item.id, RelationKind::BlockedBy, &[child.id])
        .unwrap();
    project
        .relate(item.id, RelationKind::BlockedBy, &[child.id])
        .unwrap();
    assert_eq!(project.relations(item.id).unwrap().len(), 1);
    let comment = project.create_comment(item.id, "<p>hello</p>", new.external.as_ref());
    let comment = comment.unwrap().value;
    let same = project.create_comment(item.id, "<p>hello</p>", new.external.as_ref());
    assert_eq!(same.unwrap().value.id, comment.id);

    if let Ok(module) = env::var("MURMUR_PLANE_MODULE") {
        let module: Id = module.parse().unwrap();
        project.add_to_module(module, &[item.id]).unwrap();
        assert!(project.module_items(module).unwrap().contains(&item.id));
        project.remove_from_module(module, item.id).unwrap();
    }

    // Plane notes a comment on the work item a little later.
    std::thread::sleep(Duration::from_secs(5));
    let is_ours = |id: Id| id == item.id || id == child.id;
    let changes = project.changes(&watch, |item| is_ours(item.id)).unwrap();
    let ours = changes.items.iter().filter(|item| is_ours(item.id));
    assert_eq!(ours.count(), 2);
    let is_told =
        |one: &CommentChange| matches!(one, CommentChange::New(new) if new.id == comment.id);
    assert!(changes.comments.iter().any(is_told));
    let watch = changes.watch;

    project.delete_comment(item.id, comment.id).unwrap();
    project.delete_item(child.id).unwrap();
    made.items.retain(|id| *id != child.id);
    std::thread::sleep(Duration::from_secs(5));
    let changes = project.changes(&watch, |one| one.id == item.id).unwrap();
    assert!(changes.gone.contains(&child.id));
    let gone = CommentChange::Deleted {
        item: item.id,
        id: comment.id,
    };
    assert!(changes.comments.contains(&gone));
}

fn catch_up(project: &InProject, watch: &Watch) -> Watch {
    let changes = project.changes(watch, |_| false).unwrap();
    if changes.has_more {
        catch_up(project, &changes.watch)
    } else {
        changes.watch
    }
}
