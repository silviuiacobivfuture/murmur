//! `murmur main`, and where new leads start: who has these roles, and asking to
//! move them.

use murmur_core::Label;
use murmur_proto::{Holder, Request, Role, Status};
use serde_json::json;

use super::{
    NO_ROOM, Outcome, finish,
    overview::{holding, who_leads},
    requests::{self, Open, what_next},
    welcome::foreign_owner,
};
use crate::{
    CliError, Env,
    args::{Main, MainCommand},
    daemon::{Daemon, this_machine},
    error::exit,
    look::{Look, Tone},
    text::clean,
};

pub async fn main(env: &mut Env, args: Main) -> Outcome {
    match (args.command, args.machine) {
        (Some(MainCommand::Order { machines }), _) => order(env, &machines).await,
        (None, Some(machine)) => ask(env, Role::Main, &machine).await,
        (None, None) => show(env, Role::Main).await,
    }
}

/// The request for a role that is open, wherever it is. The main machine is the
/// same in all rooms, so its request can be in another one.
async fn open(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    role: Role,
) -> Result<Option<Open>, CliError> {
    let named = match role {
        Role::Main => env.room.take(),
        Role::Lead => None,
    };
    let all = requests::roles(daemon, env, status).await;
    env.room = env.room.take().or(named);
    let is_here = |open: &Open| role == Role::Main || open.is_here();
    let mut all = all?.into_iter();
    Ok(all.find(|open| open.request.role == role && is_here(open)))
}

pub async fn ask(env: &mut Env, role: Role, machine: &str) -> Outcome {
    let to: Label = machine.parse()?;
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::AskRole {
        role,
        to: to.clone(),
    };
    let reply = daemon.perform(env, &request).await?;
    let what = match role {
        Role::Main => format!("Asked to make {to} the main machine"),
        Role::Lead => format!("Asked that new leads start on {to}"),
    };
    let status = daemon.status().await?;
    let next = match open(env, &mut daemon, &status, role).await? {
        Some(open) => what_next(&open.request, open.own(&status)),
        None => "`murmur requests` shows where to accept it.".into(),
    };
    let done = format!("{what}. Nothing moves until you accept that, within 10 minutes. {next}");
    finish(env, &reply, &done)
}

async fn order(env: &mut Env, machines: &[String]) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    if machines.is_empty() {
        let status = daemon.status().await?;
        let order = &status.roles.order;
        if env.json {
            env.print_json(&json!({ "order": order }))?;
        } else if status.room.is_none() {
            env.print(NO_ROOM)?;
        } else {
            let hint = "`murmur main order <machine> <machine>` changes it.";
            let text = format!("{}\n{}", follows(&status, order), env.look().hint(hint));
            env.print(&text)?;
        }
        return Ok(exit::OK);
    }
    let mut order: Vec<Label> = Vec::new();
    for machine in machines {
        let machine = machine.parse()?;
        if !order.contains(&machine) {
            order.push(machine);
        }
    }
    let request = Request::SetMainOrder {
        order: order.clone(),
    };
    let reply = daemon.perform(env, &request).await?;
    let done = follows(&daemon.status().await?, &order);
    finish(env, &reply, &done)
}

/// Who takes over, in words.
fn follows(status: &Status, order: &[Label]) -> String {
    let main = status.roles.main.as_ref().map(|main| &main.machine);
    let names: Vec<_> = order
        .iter()
        .filter(|name| Some(*name) != main)
        .map(Label::as_str)
        .collect();
    let main = main.map_or("the main machine", Label::as_str);
    match names.as_slice() {
        [] => format!("No other machine of yours can take over if {main} is away."),
        names => format!(
            "If {main} is away for 2 minutes, the first of these that is on takes over: {}.",
            names.join(", ")
        ),
    }
}

pub async fn show(env: &mut Env, role: Role) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let open = open(env, &mut daemon, &status, role).await?;
    let (roles, look) = (&status.roles, env.look());
    let page = status.web.as_ref().or(roles.page_url.as_ref());
    if env.json {
        let request = open.map(|open| open.request);
        env.print_json(&match role {
            Role::Main => json!({
                "main": roles.main, "page": page, "order": roles.order, "request": request,
            }),
            Role::Lead => json!({
                "lead": status.lead, "change": roles.lead_change, "leading": roles.leading,
                "starts_on": roles.lead_on, "request": request,
            }),
        })?;
        return Ok(exit::OK);
    }
    if status.room.is_none() {
        env.print(NO_ROOM)?;
        return Ok(exit::OK);
    }
    let mut text = match role {
        Role::Main => {
            let mut text = holder(&look, &status, "Main machine", roles.main.as_ref());
            let page = match page {
                Some(page) => look.paint(Tone::Code, &clean(page)),
                None => "off. Turn it on with `murmur web enable`.".into(),
            };
            text += &format!(
                "Page          {page}\n\n{}\n",
                follows(&status, &roles.order)
            );
            text
        }
        Role::Lead => match foreign_owner(&status) {
            Some(owner) => {
                let text =
                    format!("This room belongs to {owner}, who alone decides who leads there.");
                env.print(&text)?;
                return Ok(exit::OK);
            }
            None => {
                let words = who_leads(&status).map(|(tone, text)| look.paint(tone, &text));
                let title = look.paint(Tone::Quiet, &format!("{:<14}", "Lead"));
                let place = holder(&look, &status, "New leads on", roles.lead_on.as_ref());
                let why = match (&roles.lead_change, &roles.leading) {
                    (
                        _,
                        murmur_proto::Leading::Away {
                            missing: Some(missing),
                            ..
                        },
                    ) => format!("{}\n", clean(missing)),
                    (Some(change), _) => format!("{}\n", clean(&change.words)),
                    (None, _) => String::new(),
                };
                format!("{title}{}\n{why}{place}", words.concat())
            }
        },
    };
    text += "\n";
    text += &match (open, role) {
        (Some(open), _) => {
            let next = what_next(&open.request, open.own(&status));
            let title = look.paint(Tone::Move, &format!("? {}", requests::title(&open.request)));
            format!("{title}\n{next}\n")
        }
        (None, Role::Main) => look.hint(
            "It serves the page for all of your rooms. `murmur main <machine>` asks to move \
             it, `murmur main order` shows who takes over, and `murmur docs main` explains it.",
        ),
        (None, Role::Lead) => look.hint(
            "`murmur lead <agent@machine>` chooses another one, `murmur lead --start` starts a new \
             one, and `murmur lead --notes` shows what leads wrote down. If the lead is gone, \
             another one takes over by itself.",
        ),
    };
    env.print(&text)?;
    Ok(exit::OK)
}

fn holder(look: &Look, status: &Status, title: &str, holder: Option<&Holder>) -> String {
    let title = look.paint(Tone::Quiet, &format!("{title:<14}"));
    let Some(holder) = holder else {
        return format!("{title}not known yet\n");
    };
    let mut line = format!(
        "{title}{}",
        look.paint(Tone::Strong, holder.machine.as_str())
    );
    if this_machine(status) == Some(&holder.machine) {
        line += &look.paint(Tone::Quiet, "  this one");
    }
    let (tone, state) = holding(holder.state, holder.standing_in.as_ref());
    line += &look.paint(tone, &state);
    if !holder.is_chosen {
        line += &look.paint(Tone::Quiet, "  chosen by murmur, not by you");
    }
    line + "\n"
}
