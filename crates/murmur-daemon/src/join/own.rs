//! What a machine of the same Human learns by the password that was typed on it.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use murmur_core::Label;
use murmur_pair::PairError;
use murmur_proto::Secret;
use tokio::time::timeout;

use super::{Offer, With, come_in, stretch};
use crate::{
    DaemonError,
    guard::blocking,
    hub::{Hub, Net},
    human::keep_password,
    own::{
        carry_over,
        password::{self, learn, open},
    },
};

/// The password follows right after the log. Without it this machine has none to log in
/// with, so a slow one is waited for.
const ARRIVES: Duration = Duration::from_secs(30);

/// What a machine takes along into a room of its own Human.
#[derive(Clone, Default)]
pub(crate) struct Brought {
    /// What checks the password, if somebody proved it here.
    pub(crate) proven: Option<Vec<u8>>,
    /// The group of the machines until now. If murmur stops in the middle, either all of
    /// it is there or nothing.
    pub(crate) before: Option<Arc<Hub>>,
}

impl With {
    pub(super) fn typed(self) -> Option<Secret> {
        match self {
            Self::Password(_, password) => Some(password),
            Self::Invitation(..) => None,
        }
    }
}

impl Brought {
    /// What checks a password is slow to make, so it begins while the room is asked. It
    /// is kept only if the room takes the password.
    pub(super) fn begin(with: &With) -> impl Future<Output = Result<Self, DaemonError>> + use<> {
        let made = match with {
            With::Password(_, password) => Ok(tokio::spawn(stretch(password.clone()))),
            With::Invitation(_, brought) => Err(brought.clone().unwrap_or_default()),
        };
        async {
            match made {
                Ok(made) => Ok(Self {
                    proven: Some(made.await.map_err(|_| PairError::Internal)??),
                    before: None,
                }),
                Err(brought) => Ok(brought),
            }
        }
    }

    pub(super) fn keep(&self, hub: &Hub) -> Result<(), DaemonError> {
        match &self.before {
            Some(before) => carry_over(before, hub),
            None => hub.with(|active| keep_password(&active.engine, self.proven.as_ref())),
        }
    }
}

/// Joins the group of the own machines, which no search for rooms shows.
pub(crate) async fn log_in(
    hub: &Arc<Hub>,
    net: &Net,
    (through, (room, name)): (SocketAddr, ([u8; 16], Label)),
    machine: Label,
    password: Secret,
) -> Result<(), DaemonError> {
    let with = With::Password(Some(Offer { room, name }), password);
    come_in(hub, net, (through, Some(room)), machine, with, Vec::new()).await
}

/// What checks the password is made with chance, so the one of the room has other bytes
/// than the one that this machine made. The two are the same password if what was typed
/// opens both. Later, other bytes mean that somebody changed it.
pub(super) async fn compare_with_shared(hub: &Hub, password: Secret) -> Result<(), DaemonError> {
    let mut changes = hub.changes.subscribe();
    let arrives = async {
        loop {
            changes.borrow_and_update();
            if let Some(shared) = hub.with(|active| password::shared(&active.engine))? {
                return Ok::<_, DaemonError>(Some(shared));
            }
            if changes.changed().await.is_err() {
                return Ok(None);
            }
        }
    };
    let Ok(Ok(Some(shared))) = timeout(ARRIVES, arrives).await else {
        return Ok(());
    };
    // It let this machine in with the password of before. That one stays proven here.
    let Ok(typed) = blocking(move || open(shared, &password)).await else {
        return Ok(());
    };
    hub.with(|active| {
        keep_password(&active.engine, Some(&typed.verifier))?;
        learn(&active.engine, &typed)
    })
}
