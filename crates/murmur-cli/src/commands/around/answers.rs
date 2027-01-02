//! The yes and the no to somebody on the net, and going into a room after their yes.

use murmur_proto::{AroundAsk, KnockInfo};

use super::{ask, asked, cards};
use crate::{
    Env,
    commands::{Outcome, finish, room},
    daemon::Daemon,
    ids::short,
    text::clean,
};

pub async fn accept(env: &mut Env, daemon: &mut Daemon, knock: &KnockInfo, yes: bool) -> Outcome {
    let who = &knock.name;
    if !yes {
        env.note(&cards::knock(&env.look(), knock));
    }
    let (question, done) = match &knock.agent_for {
        None => {
            env.note(&format!(
                "{who} can then write to agents in this room, and bring their own. They get no \
                 access to your agents by this. murmur cannot check that the name is true."
            ));
            (
                format!("Let {who} into this room?"),
                format!("{who} can enter this room now, for one day."),
            )
        }
        Some(room) => {
            env.note(&format!(
                "This machine then enters the room {room} of {who}. {who} gets no agent by this. \
                 The request comes again there, and you choose the agent and the access."
            ));
            (
                format!("Enter the room {room} of {who}?"),
                format!(
                    "This machine is in the room {room} now. Run `murmur person requests` there, \
                     and choose the agent."
                ),
            )
        }
    };
    env.confirm(&question, yes)?;
    let request = ask(AroundAsk::Yes { knock: knock.id });
    let reply = daemon.perform(env, &request).await?;
    finish(env, &reply, &done)
}

pub async fn refuse(
    env: &mut Env,
    daemon: &mut Daemon,
    one: &KnockInfo,
    why: String,
    block: bool,
) -> Outcome {
    let knock = one.id;
    let request = ask(AroundAsk::No { knock, why, block });
    let reply = daemon.perform(env, &request).await?;
    let done = match block {
        true => format!(
            "You said no to {}. You get no more requests from {}.",
            one.name,
            clean(&one.source)
        ),
        false => format!("You said no to {}, request {}.", one.name, short(one.id)),
    };
    finish(env, &reply, &done)
}

pub async fn enter(env: &mut Env, daemon: &mut Daemon, id: &str, machine: Option<&str>) -> Outcome {
    let one = asked(env, daemon, id).await?;
    let machine = room::choose_machine(env, machine, &[]).await?;
    let request = ask(AroundAsk::Enter {
        id: one.id,
        machine,
    });
    let reply = daemon.perform(env, &request).await?;
    let done = format!("This machine is in the room {} now.", one.room);
    finish(env, &reply, &done)
}
