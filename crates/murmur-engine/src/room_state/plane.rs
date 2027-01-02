//! Which Plane a room has.

use murmur_proto::AccountId;

use super::State;

impl State {
    pub(super) fn take_plane(
        &mut self,
        (address, workspace): (&String, &String),
        account: Option<&AccountId>,
    ) {
        let plane = Some((address.clone(), workspace.clone())).filter(|(to, _)| !to.is_empty());
        if self.plane != plane {
            // Somebody from the old one is nobody there.
            self.you = None;
        }
        // Another Plane does not have these projects. Until 0.8 they stayed, and what
        // old entries mean must not change.
        let is_other = plane.is_some() && self.plane_of_projects.is_some();
        if account.is_some() && is_other && self.plane_of_projects != plane {
            self.work.clear();
            self.projects.clear();
        }
        if plane.is_some() {
            self.plane_of_projects.clone_from(&plane);
        }
        self.account = account.filter(|_| plane.is_some()).cloned();
        self.plane = plane;
    }
}
