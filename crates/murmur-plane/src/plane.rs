use std::sync::Arc;

use ureq::tls::RootCerts;

use crate::{
    Address, ApiKey, Id, InProject, Limits, Member, PlaneError, Project, Server, User, WorkItem,
    http::Http, net, v1,
};

/// A Plane server and the key to it. Making one does not connect yet.
#[derive(Debug, Clone)]
pub struct Plane {
    http: Arc<Http>,
}

impl Plane {
    pub fn new(address: Address, key: ApiKey) -> Self {
        Self::build(address, key, RootCerts::PlatformVerifier, Limits::default())
    }

    fn build(address: Address, key: ApiKey, roots: RootCerts, limits: Limits) -> Self {
        Self {
            http: Arc::new(Http::new(address, key, roots, limits)),
        }
    }

    /// Like [`Plane::new`], with other limits, and with the certificates of the
    /// Human's own authority in PEM form. Then only that authority is trusted;
    /// without one it is whatever this machine trusts.
    pub fn with(
        address: Address,
        key: ApiKey,
        authority: Option<&[u8]>,
        limits: Limits,
    ) -> Result<Self, PlaneError> {
        let roots = match authority {
            Some(pem) => net::authorities(pem)?,
            None => RootCerts::PlatformVerifier,
        };
        Ok(Self::build(address, key, roots, limits))
    }

    /// Other machines use the same key. This process sends no more than this in any
    /// minute, over all its clients with the key.
    pub fn share(&self, per_minute: usize) {
        self.http.meter.share(per_minute);
    }

    /// Finds out what is at the address and whether the key fits. The key is only
    /// sent to a server that looks like Plane.
    pub fn check(&self) -> Result<Server, PlaneError> {
        v1::check::server(&self.http)
    }

    /// Whom the key belongs to.
    pub fn me(&self) -> Result<User, PlaneError> {
        v1::check::me(&self.http)
    }

    /// One workspace, by the name it has in Plane's addresses. Version 1 of the API
    /// cannot list them, so the Human has to enter it.
    pub fn workspace(&self, slug: &str) -> Result<InWorkspace, PlaneError> {
        Ok(InWorkspace {
            http: self.http.clone(),
            slug: workspace_name(slug)?.into(),
        })
    }
}

/// Reads the name of a workspace, as it is in Plane's addresses.
pub fn workspace_name(typed: &str) -> Result<&str, PlaneError> {
    let slug = typed.trim().trim_matches('/');
    let is_valid = (1..=100).contains(&slug.len())
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    match is_valid {
        true => Ok(slug),
        false => Err(PlaneError::Input(
            "a workspace is named as in Plane's address, in letters, digits, - and _",
        )),
    }
}

/// What the key can do in one workspace.
#[derive(Debug, Clone)]
pub struct InWorkspace {
    pub(crate) http: Arc<Http>,
    pub(crate) slug: String,
}

impl InWorkspace {
    /// Whether the key opens this workspace.
    pub fn check(&self) -> Result<(), PlaneError> {
        v1::check::workspace(self)
    }

    /// The projects that the owner of the key can see, archived ones included.
    pub fn projects(&self) -> Result<Vec<Project>, PlaneError> {
        v1::lists::projects(self)
    }

    /// Everybody in the workspace. Guests may not read it.
    pub fn members(&self) -> Result<Vec<Member>, PlaneError> {
        v1::members::of_workspace(self)
    }

    /// A work item by the name that people use, such as `WEB-12`.
    pub fn item(&self, name: &str) -> Result<WorkItem, PlaneError> {
        v1::items::by_name(self, name)
    }

    /// One project. Nothing is sent, so it is not known yet whether it exists.
    pub fn project(&self, id: Id) -> InProject {
        InProject {
            http: self.http.clone(),
            slug: self.slug.clone(),
            id,
        }
    }
}
