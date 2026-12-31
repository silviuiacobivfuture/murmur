//! Repairs of the hotkeys. The program sets them up, in a process of its own.

use murmur_client::ClientError;
use murmur_proto::Failure;

use crate::{CliError, Env};

pub(super) fn repair(env: &mut Env, program: &str, args: &[&str]) -> Result<(), CliError> {
    let failed = |why: String| {
        CliError::Client(ClientError::Refused(Failure {
            code: "hotkey.repair".into(),
            message: "the hotkeys were not repaired".into(),
            why,
            fix: "run `murmur hotkeys install`, which says more".into(),
        }))
    };
    match env.system.run(program, args) {
        Ok(ran) if ran.success => Ok(()),
        Ok(ran) => Err(failed(ran.stderr.trim().into())),
        Err(error) => Err(failed(error.to_string())),
    }
}
