//! The Human's yes for a machine: by SSH, or for new agents.

use murmur_client::ClientError;
use murmur_proto::{Reply, Request, Secret};

use crate::{
    CliError, Env,
    daemon::{Daemon, PASSWORD},
};

/// Sends it, and asks for what that machine wants to see besides the PIN: the murmur
/// password, or the PIN from before it changed. `make` gets both, in that order.
pub async fn say(
    env: &mut Env,
    daemon: &mut Daemon,
    make: impl Fn(Option<Secret>, Option<Secret>) -> Request,
) -> Result<Reply, CliError> {
    let (mut password, mut before) = (None, None);
    loop {
        let request = make(password.clone(), before.clone());
        let failure = match daemon.request(env, &request).await {
            Err(CliError::Client(ClientError::Refused(failure))) => failure,
            done => return done,
        };
        let is_first = password.is_none() && before.is_none();
        match failure.code.as_str() {
            "proof.paused" if is_first => {
                env.note(&format!("{}. {}.", failure.message, failure.why));
                before = typed(env, "PIN from before, or Enter to use the password: ")?;
            }
            "proof.password" if is_first => {
                env.note(&format!("{}. {}.", failure.message, failure.why));
            }
            _ => return Err(CliError::Client(ClientError::Refused(failure))),
        }
        if before.is_none() {
            password = typed(env, PASSWORD)?;
        }
        if password.is_none() && before.is_none() {
            return Err(CliError::Client(ClientError::Refused(failure)));
        }
    }
}

fn typed(env: &mut Env, prompt: &str) -> Result<Option<Secret>, CliError> {
    Ok(env.pin(prompt)?.filter(|typed| !typed.0.is_empty()))
}
