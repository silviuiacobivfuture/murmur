//! Two agents that change the same files at once undo the work of each other. So the
//! machine of a worker holds its next task while somebody works in the same copy.

use std::path::{Path, PathBuf};

use murmur_core::Label;
use murmur_proto::{AgentRef, AgentStatus, TaskState};

use super::view::View;
use crate::Engine;

/// The copy of a repository that a folder is in, which a git worktree is too. Without git
/// it is the folder itself.
fn copy_of(folder: &str) -> Option<PathBuf> {
    let folder = Path::new(folder);
    if folder.as_os_str().is_empty() {
        return None;
    }
    let mut above = folder.ancestors();
    let found = above.find(|one| one.join(".git").exists());
    Some(found.unwrap_or(folder).to_owned())
}

impl Engine {
    /// Whoever works in the same files as the worker of a task. Only for agents here,
    /// since nobody else can look at the folders. A task that waits, or whose agent is
    /// off, holds nobody back.
    pub(super) fn same_copy(&self, view: &View<'_>, all: &[View<'_>]) -> Option<Label> {
        let own = self.id();
        let worker = view.fold.worker.as_ref().filter(|one| one.machine == own)?;
        let others = all.iter().filter(|other| {
            other.id != view.id
                && other.state == TaskState::InWork
                && other.fold.waits.is_none()
                && !other.fold.paced.is_written()
                && !self.rules_of(other).is_off()
        });
        let others = others.filter_map(|other| other.fold.worker.as_ref());
        let mut others = others.filter(|one| one.machine == own && *one != worker);
        let first = others.next()?;
        let place = |agent: &AgentRef| {
            let mut known = self.agents.list().into_iter();
            let found = known.find(|one| one.name == agent.agent)?;
            Some((copy_of(&found.folder)?, found.status))
        };
        let (mine, _) = place(worker)?;
        let is_here = |agent: &&AgentRef| {
            place(agent)
                .is_some_and(|(copy, status)| copy == mine && status != AgentStatus::Offline)
        };
        let mut all = std::iter::once(first).chain(others);
        all.find(is_here).map(|one| one.agent.clone())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_worktree_is_a_copy_of_its_own() {
        let home = tempfile::tempdir().unwrap();
        let shop = home.path().join("shop");
        let tree = shop.join("trees/one");
        std::fs::create_dir_all(shop.join(".git")).unwrap();
        std::fs::create_dir_all(shop.join("src/page")).unwrap();
        std::fs::create_dir_all(tree.join("src")).unwrap();
        std::fs::write(tree.join(".git"), "gitdir: elsewhere").unwrap();
        let copy = |folder: &Path| copy_of(&folder.to_string_lossy());
        assert_eq!(copy(&shop.join("src/page")), Some(shop.clone()));
        assert_eq!(copy(&tree.join("src")), Some(tree));
        assert_eq!(copy_of(""), None);
        assert_eq!(copy_of("/x/none"), Some("/x/none".into()));
    }
}
