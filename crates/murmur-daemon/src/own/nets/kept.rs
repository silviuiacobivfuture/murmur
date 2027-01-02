//! The last move of a room that began on this machine, as it is kept on disk.

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_proto::{MoveState, MoveStep, NetId, RoomMove};
use serde::{Deserialize, Serialize};

use super::{load, save};
use crate::{
    DaemonError,
    hub::{Hub, now},
};

const MOVE: &str = "own_net_move";
/// How long a move is shown after it is over.
const SHOWN: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Step {
    /// Its key in the group. `None` if it is not known there.
    pub(super) machine: Option<MachineId>,
    pub(super) name: Label,
    pub(super) is_this: bool,
    /// It can be told to stay there with this.
    pub(super) trial: Option<String>,
    /// murmur switched it, so it can be taken back.
    pub(super) was_moved: bool,
    pub(super) state: MoveState,
}

impl Step {
    pub(super) fn is_open(&self) -> bool {
        matches!(self.state, MoveState::Moving { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Move {
    pub(super) room: [u8; 16],
    pub(super) name: Label,
    pub(super) from: Option<(NetId, Label)>,
    pub(super) to: (NetId, Label),
    pub(super) at: u64,
    pub(super) is_back: bool,
    pub(super) steps: Vec<Step>,
}

impl Move {
    pub(super) fn is_over(&self) -> bool {
        !self.steps.iter().any(Step::is_open)
    }

    /// Where it can go back to.
    pub(super) fn back(&self) -> Option<&(NetId, Label)> {
        let from = self.from.as_ref();
        from.filter(|from| !self.is_back && self.is_over() && from.0 != self.to.0)
    }
}

pub(super) fn kept(engine: &Engine) -> Result<Option<Move>, DaemonError> {
    load(engine, MOVE)
}

pub(super) fn keep(hub: &Hub, kept: &Move) -> Result<(), DaemonError> {
    hub.with(|active| save(&active.engine, MOVE, &Some(kept)))?;
    hub.changed();
    Ok(())
}

pub(super) fn is_moving(engine: &Engine) -> Result<bool, DaemonError> {
    Ok(kept(engine)?.is_some_and(|kept| !kept.is_over()))
}

pub(super) fn shown(engine: &Engine) -> Result<Option<RoomMove>, DaemonError> {
    let kept = kept(engine)?.filter(|kept| !kept.is_over() || kept.at + SHOWN > now());
    Ok(kept.map(|kept| RoomMove {
        back: kept.back().map(|(_, name)| name.clone()),
        is_over: kept.is_over(),
        room: kept.name,
        to: kept.to.1,
        at: kept.at,
        machines: kept
            .steps
            .into_iter()
            .map(|step| MoveStep {
                name: step.name,
                is_this: step.is_this,
                state: step.state,
            })
            .collect(),
    }))
}

#[cfg(test)]
mod tests {
    use murmur_proto::{Failure, MoveFate};

    use super::*;

    fn step(name: &str, state: MoveState) -> Step {
        Step {
            machine: None,
            name: name.parse().unwrap(),
            is_this: name == "desk",
            trial: None,
            was_moved: state == MoveState::There,
            state,
        }
    }

    fn net(name: &str) -> (NetId, Label) {
        let id = NetId {
            server: format!("https://{name}.example"),
            tailnet: name.into(),
        };
        (id, name.parse().unwrap())
    }

    fn a_move(steps: Vec<Step>) -> Move {
        Move {
            room: [7; 16],
            name: "shop".parse().unwrap(),
            from: Some(net("home")),
            to: net("work"),
            at: 5,
            is_back: false,
            steps,
        }
    }

    #[test]
    fn it_goes_back_only_once_and_only_when_it_is_over() {
        let open = a_move(vec![
            step("desk", MoveState::There),
            step("laptop", MoveState::Moving { until: 9 }),
        ]);
        assert!(!open.is_over() && open.back().is_none());
        let over = a_move(vec![
            step("desk", MoveState::There),
            step("laptop", MoveState::WentBack),
        ]);
        assert!(over.is_over());
        assert_eq!(over.back(), Some(&net("home")));
        let back = Move {
            is_back: true,
            ..over.clone()
        };
        assert!(back.back().is_none());
        let same = Move {
            from: Some(net("work")),
            ..over
        };
        assert!(same.back().is_none());
    }

    /// It is read after murmur started again.
    #[test]
    fn it_is_kept_as_it_was() {
        let failure = Failure {
            code: "net.no_login".into(),
            message: "m".into(),
            why: "w".into(),
            fix: "f".into(),
        };
        let all = a_move(vec![
            step("desk", MoveState::Moving { until: 9 }),
            step("laptop", MoveState::Refused(failure)),
            step("shop", MoveState::Left(MoveFate::Off)),
        ]);
        let text = serde_json::to_string(&Some(&all)).unwrap();
        let read: Option<Move> = serde_json::from_str(&text).unwrap();
        assert_eq!(read, Some(all));
    }
}
