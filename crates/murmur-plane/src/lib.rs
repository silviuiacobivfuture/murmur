//! A client for Plane, the project management server, whether in the cloud or on
//! the Human's own machine.
//!
//! [`Plane`] is a server together with a key, [`InWorkspace`] one of its workspaces
//! and [`InProject`] one project. All calls block, so asynchronous code has to give
//! them a thread. Clones share one count of requests, and so do clients that were
//! made separately with the same key.
//!
//! ```no_run
//! use murmur_plane::{Address, ApiKey, Plane, Watch};
//!
//! # fn main() -> Result<(), murmur_plane::PlaneError> {
//! let plane = Plane::new(Address::parse("https://plane.example.com")?, ApiKey::new("...")?);
//! println!("{:?}", plane.check()?);
//! let workspace = plane.workspace("my-company")?;
//! for project in workspace.projects()?.iter().filter(|project| project.is_member) {
//!     let changes = workspace.project(project.id).changes(&Watch::new(), |_| true)?;
//!     println!("{}: {} work items", project.name, changes.items.len());
//! }
//! # Ok(())
//! # }
//! ```

mod address;
mod board;
mod changes;
mod error;
mod html;
mod http;
mod id;
mod key;
mod limits;
mod meter;
mod model;
mod net;
mod plane;
mod project;
mod survey;
mod text;
mod time;
mod v1;
mod write;

pub use address::Address;
#[cfg(any(test, feature = "false-board"))]
pub use board::FalseBoard;
pub use board::{Board, BoardError, Lists, PlaneBoard, differs};
pub use changes::{Changes, CommentChange, Watch};
pub use error::PlaneError;
pub use html::{RichText, html_to_text, text_to_html};
pub use id::Id;
pub use key::ApiKey;
pub use limits::Limits;
pub use model::{
    Activity, Api, Comment, Cycle, EstimatePoint, External, History, Label, Member, Module,
    Priority, Project, Relation, RelationKind, Role, Server, State, StateGroup, User, WorkItem,
};
pub use plane::{InWorkspace, Plane, workspace_name};
pub use project::{InProject, Membership};
pub use survey::{Survey, Surveyed};
pub use time::{Date, Moment};
pub use write::{Change, Created, NewModule, NewWorkItem, WorkItemChange, Written};
