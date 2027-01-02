//! Helpers for the connection to Plane. Its key must be nowhere but in the request.

use murmur_proto::{AccountId, PlaneAsk, PlaneCheck, Reply, Request, Secret, Status};

use super::*;

pub const PAGE: &str = "https://plane.example.com/shop/projects";

/// A daemon that finds this with a key.
pub fn finds(state: Status, found: PlaneCheck) -> impl FnMut(&Request) -> Reply + Send {
    let mut others = careful(state);
    move |request| match request {
        Request::Plane(PlaneAsk::Check { .. }) => Reply::PlaneCheck(found.clone()),
        other => others(other),
    }
}

pub fn connected(world: &World) -> Option<Request> {
    let mut changes = world.changes().into_iter();
    changes.find(|it| matches!(it, Request::Plane(PlaneAsk::Connect { .. })))
}

/// Not on the screen, and not in a question.
pub fn assert_secret(world: &World) {
    let prompts = world.prompts.lock().unwrap().join("\n");
    let said = world.out.text() + &world.err.text() + &prompts;
    assert!(
        !said.contains(KEY) && !said.contains("0123456789"),
        "{said}"
    );
}

pub fn disconnect(id: &str) -> Request {
    Request::Plane(PlaneAsk::Disconnect {
        account: Some(AccountId(id.into())),
    })
}
