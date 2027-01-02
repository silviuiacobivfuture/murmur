//! `murmur service`.

use murmur_proto::{LocalAsk, Reply};

use super::{Outcome, finish, there};
use crate::{
    Env,
    args::Service,
    error::exit,
    look::Tone,
    service::{Action, ServiceState},
};

pub async fn run(env: &mut Env, command: Option<Service>) -> Outcome {
    let (action, done) = match command.unwrap_or(Service::Status) {
        Service::Status => return status(env),
        Service::Enable => (
            Action::Enable,
            "murmur is running and starts at every login.",
        ),
        Service::Disable => (
            Action::Disable,
            "murmur no longer starts at login. Stop it now with `murmur service stop`.",
        ),
        Service::Start => (Action::Start, "murmur is started."),
        Service::Stop => (Action::Stop, "murmur is stopped."),
        Service::Restart { on, yes } => {
            there::set(env, on.on).await?;
            if env.on.is_some() {
                env.sure = yes.yes;
                return there::local(env, LocalAsk::Restart).await;
            }
            (Action::Restart, "murmur is restarted.")
        }
    };
    env.service.apply(action, env.system.as_mut())?;
    finish(env, &Reply::Done, done)
}

fn status(env: &mut Env) -> Outcome {
    let state = env.service.state(env.system.as_mut())?;
    if env.json {
        env.print_json(&serde_json::json!({ "service": state }))?;
    } else {
        let text = view(env, &state);
        env.print(&text)?;
    }
    Ok(exit::OK)
}

fn view(env: &Env, state: &ServiceState) -> String {
    let look = env.look();
    let word = |good: bool, yes: &str, no: &str| {
        if good {
            look.paint(Tone::Good, &format!("✓ {yes}"))
        } else {
            look.paint(Tone::Warn, &format!("- {no}"))
        }
    };
    let mut text = format!(
        "Running         {}  {}\nStarts at login {}\n",
        word(state.running, "yes", "no"),
        look.paint(Tone::Quiet, &crate::text::clean(&state.detail)),
        word(state.enabled, "yes", "no"),
    );
    if state.outdated {
        text += "The service file belongs to another murmur version or location.\n";
    }
    if state.edited {
        text += "You changed the service file, so murmur leaves it as it is, also in an update. \
                 To get the usual one, delete it and run `murmur service enable`.\n";
    }
    let next = match state {
        _ if state.outdated => "Update it with `murmur service restart`.",
        ServiceState { enabled: false, .. } => "Turn both on with `murmur service enable`.",
        ServiceState { running: false, .. } => "Start it with `murmur service start`.",
        _ => return text,
    };
    text + &look.hint(next)
}
