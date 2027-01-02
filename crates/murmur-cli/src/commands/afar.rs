//! The checks and repairs of `murmur doctor`, for another machine of the Human that asks.

use murmur_proto::{AtLogin, Failure, LocalCheck};

use super::doctor;
use crate::{
    Env,
    check::{Check, Level, Repair},
    service::{Action, ServiceState},
};

/// What has to happen after the answer, since the daemon ends with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    Restart,
    Enable,
}

/// Those that need no answer of the Human, no other password, and change nothing
/// outside murmur and its hotkeys.
fn is_quiet(repair: Repair) -> bool {
    match repair {
        Repair::EnableService
        | Repair::RestartService
        | Repair::MoveOn
        | Repair::Plugin
        | Repair::Hotkeys
        | Repair::ReloadI3 => true,
        Repair::AllowIncoming | Repair::Firewall | Repair::Tailscale => false,
    }
}

fn told(check: Check) -> LocalCheck {
    LocalCheck {
        name: check.name.into(),
        level: match check.level {
            Level::Ok => "ok",
            Level::Warning => "warning",
            Level::Problem => "problem",
        }
        .into(),
        found: check.found,
        lost: check.lost,
        fix: check.fix,
        code: check.code.map(String::from),
        can_repair: check.repair.is_some_and(is_quiet),
    }
}

pub async fn examine(env: &mut Env) -> Vec<LocalCheck> {
    let checks = doctor::examine(env).await;
    checks.into_iter().map(told).collect()
}

/// Repairs what it can now, and says what is left and what failed.
pub async fn repair(env: &mut Env) -> (Vec<LocalCheck>, Vec<Failure>, Option<Then>) {
    let checks = doctor::examine(env).await;
    let mut done = Vec::new();
    let (mut failed, mut then) = (Vec::new(), None);
    let repairs = checks.iter().filter_map(|check| check.repair);
    for repair in repairs.filter(|repair| is_quiet(*repair)) {
        if done.contains(&repair) {
            continue;
        }
        done.push(repair);
        match repair {
            Repair::EnableService => then = Some(Then::Enable),
            Repair::RestartService => then = then.or(Some(Then::Restart)),
            repair => failed.extend(
                doctor::apply(env, repair)
                    .await
                    .err()
                    .map(|error| error.failure()),
            ),
        }
    }
    (examine(env).await, failed, then)
}

/// Whether something starts the daemon again after it ends.
pub fn can_restart(env: &mut Env) -> bool {
    let state = env.service.state(env.system.as_mut());
    matches!(state, Ok(ServiceState { running: true, .. }))
}

/// Whether murmur starts at login there, or why that system cannot do it.
pub fn at_login(env: &mut Env) -> AtLogin {
    match env.service.state(env.system.as_mut()) {
        Ok(state) => AtLogin {
            enabled: state.enabled,
            problem: None,
        },
        Err(error) => AtLogin {
            enabled: false,
            problem: Some(error.failure()),
        },
    }
}

/// From the next login on. murmur runs, since it asks, and it goes on.
pub fn set_at_login(env: &mut Env, enabled: bool) -> Result<(), Failure> {
    let action = match enabled {
        true => Action::EnableLater,
        false => Action::Disable,
    };
    let done = env.service.apply(action, env.system.as_mut());
    done.map_err(|error| error.failure())
}

pub fn carry_out(env: &mut Env, then: Then) -> Result<(), Failure> {
    let action = match then {
        Then::Restart => Action::Restart,
        Then::Enable => Action::Enable,
    };
    let done = env.service.apply(action, env.system.as_mut());
    done.map_err(|error| error.failure())
}
