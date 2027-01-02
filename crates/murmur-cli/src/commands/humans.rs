//! `murmur invite`, `accept` and `humans`: other people in a room.

use murmur_core::{Label, Named, check_name};
use murmur_proto::{HumanInfo, Invitation, Reply, Request, Secret, Status};

use super::{NO_ROOM, Outcome, finish, room, welcome};
use crate::{
    CliError, Env,
    args::{self, Humans},
    daemon::{Daemon, PASSWORD},
    error::exit,
    look::{Look, Tone},
    table::{Cell, cell, column, table},
    text::count,
};

/// What it means to share a room. Holds in both directions.
const SEEN: [&str; 2] = [
    "The names of all Humans, machines, agents and projects in this room, and what each agent \
     is working on now.",
    "Messages and files between their agents and yours. These wait for your approval, unless \
     you chose otherwise for an agent.",
];
const PRIVATE: [&str; 3] = [
    "What you copy and paste, and conversations that they take no part in.",
    "Your other rooms, your PIN and your murmur password.",
    "Approvals, settings, restarts and updates of your own machines and agents. Only you decide \
     about those.",
];

const OWN_MACHINE: &str = "\nThis invitation makes this machine one of the person who made it. \
                           They can then read its messages in that room, and approve for \
                           its agents. If you did not make it yourself on another machine of \
                           yours, stop.";

fn show_trust(env: &mut Env) {
    let look = env.err_look();
    let mut text = String::from(
        "\nShare a room only with people you trust, such as colleagues in your office. \
         Messages from their agents can influence what yours do.\n\n",
    );
    let mut list = |title: &str, lines: &[&str]| {
        text += &look.heading(title);
        for line in lines {
            let line = crate::text::indent(line, 4, look.width);
            text += &format!("  - {}\n", line.trim_start());
        }
    };
    list("What each of you sees of the other", &SEEN);
    list("What stays with each of you", &PRIVATE);
    env.note(&text);
}

pub async fn invite(env: &mut Env, args: args::Invite) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let Some(room) = &status.room else {
        env.print(NO_ROOM)?;
        return Ok(exit::FAILED);
    };
    let human = args
        .human
        .map(|name| check_name(Named::Human, &name))
        .transpose()?;
    if args.cancel {
        let done = match &human {
            Some(human) => format!("The invitation for {human} does not work any more."),
            None => "The invitation for your other machine does not work any more.".into(),
        };
        let request = Request::CancelInvitation { human };
        let reply = daemon.perform(env, &request).await?;
        return finish(env, &reply, &done);
    }
    let own = status.humans.iter().find(|human| human.is_you);
    let is_owner = own.is_some_and(|own| own.is_owner);
    let own_name = args.own.map(|name| check_name(Named::Human, &name));
    let mut owner = own_name.transpose()?;
    let mut password = None;
    if let Some(human) = &human
        && is_owner
    {
        if !args.yes.yes {
            show_trust(env);
        }
        let question = format!("Invite {human} to room {room}?");
        env.confirm(&question, args.yes.yes)?;
        if owner.is_none() && own.is_some_and(|own| own.name.is_none()) {
            owner = Some(room::ask_name(
                env,
                Named::Human,
                &format!("What should {human} call you?"),
                None,
                "your name",
                "--as <your name>",
            )?);
        }
        password = Some(super::password::typed(env, PASSWORD)?);
    }
    let request = Request::Invite {
        human: human.clone(),
        owner,
        password,
    };
    let Reply::Invited { code, expires } = daemon.request(env, &request).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        let value = serde_json::json!({ "code": code.0, "expires": expires });
        env.print_json(&value)?;
        return Ok(exit::OK);
    }
    let whom = human.map_or("your other machine".into(), |human| human.to_string());
    env.note(&format!(
        "\nThis is the invitation for {whom}. It works once, until tomorrow at this time, and \
         only while this machine is online. Send it in a way that nobody else can read.\n"
    ));
    env.print(&code.0)?;
    env.note(
        "\nConnect the other machine to the same Tailscale or Headscale network. Install murmur \
         there, and run `murmur accept`. It asks for this code.",
    );
    env.note(&format!(
        "\nThen, in each Claude session there that should work here, type `/murmur in {room}`. \
         Those agents appear in `murmur agents`, and you can write to them."
    ));
    Ok(exit::OK)
}

pub async fn accept(env: &mut Env, args: args::Accept) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let code = match args.code {
        Some(code) => code,
        None => env.ask_line("Invitation: ", "the invitation", "the code itself")?,
    };
    // Before any question, so that nobody answers them in vain.
    let invitation = code.parse::<Invitation>();
    let Invitation { is_own: own, .. } = invitation.map_err(|_| CliError::Invitation)?;
    let question = if own {
        env.note(OWN_MACHINE);
        "Did you make this invitation yourself?"
    } else {
        if !args.yes.yes {
            show_trust(env);
        }
        "Join this room?"
    };
    env.confirm(question, args.yes.yes)?;
    let machine = match (&env.on, args.machine.as_deref()) {
        (Some(on), None) => on.clone(),
        (_, name) => room::choose_machine(env, name, &[]).await?,
    };
    env.note("Joining...");
    let request = Request::AcceptInvitation {
        code: Secret(code),
        machine,
        another: true,
        own,
    };
    let reply = daemon.perform(env, &request).await?;
    if let Some(on) = env.on.clone() {
        return finish(
            env,
            &reply,
            &format!("{on} is in the room of the invitation now."),
        );
    }
    let status = daemon.status().await?;
    welcome::show(env, status)
}

pub async fn run(env: &mut Env, command: Option<Humans>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    match command.unwrap_or(Humans::List) {
        Humans::List => {
            let status = daemon.status().await?;
            if env.json {
                env.print_json(&serde_json::json!({
                    "humans": status.humans, "invitations": status.invitations,
                }))?;
                return Ok(exit::OK);
            }
            let text = match status.room {
                Some(_) => view(&env.look(), &status),
                None => NO_ROOM.into(),
            };
            env.print(&text)?;
            Ok(exit::OK)
        }
        Humans::Name { name } => {
            let name = check_name(Named::Human, &name)?;
            let done = format!("The others in this room see you as {name} now.");
            let reply = daemon.perform(env, &Request::NameHuman { name }).await?;
            finish(env, &reply, &done)
        }
        Humans::Remove { human, yes } => {
            let human: Label = human.parse()?;
            if !yes.yes {
                env.note(&format!(
                    "All machines of {human} leave the room. They keep what they already \
                     received, and need a new invitation to come back."
                ));
            }
            env.confirm(&format!("Remove {human} from the room?"), yes.yes)?;
            let done = format!("Removed {human}.");
            let request = Request::RemoveHuman { human };
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, &done)
        }
    }
}

/// What to call someone, and that it is you.
pub fn called(human: &HumanInfo) -> String {
    match (&human.name, human.is_you) {
        (Some(name), true) => format!("{name} (you)"),
        (Some(name), false) => name.to_string(),
        (None, true) => "you".into(),
        (None, false) => "the owner".into(),
    }
}

/// What is between this Human and somebody else, without a word of it.
fn written(human: &HumanInfo) -> Cell {
    let Some(chat) = &human.chat else {
        return "".into();
    };
    match (chat.is_blocked, chat.unread) {
        (true, _) => cell(Tone::Warn, "blocked"),
        (false, 0) if chat.is_outdated => cell(Tone::Quiet, "after their update"),
        (false, 0) => "".into(),
        (false, unread) => cell(Tone::Warn, format!("{unread} new")),
    }
}

fn view(look: &Look, status: &Status) -> String {
    let row = |human: &HumanInfo| {
        let machines: Vec<_> = human.machines.iter().map(Label::as_str).collect();
        let role = if human.is_owner { "owner" } else { "invited" };
        vec![
            cell(Tone::Strong, called(human)),
            role.into(),
            written(human),
            machines.join(", ").into(),
        ]
    };
    let rows: Vec<_> = status.humans.iter().map(row).collect();
    let columns = [
        column("HUMAN"),
        column("ROLE"),
        column("MESSAGES"),
        column("MACHINES"),
    ];
    let mut text = table(look, &columns, &rows);
    if !status.invitations.is_empty() {
        let open = count(status.invitations.len(), "invitation", "invitations");
        text += &format!("\n{}", look.heading(&format!("{open} not used yet")));
        for invitation in &status.invitations {
            let whom = invitation.human.as_ref();
            let whom = whom.map_or("your other machine", Label::as_str);
            text += &format!("  {whom}, until {}\n", look.time(invitation.expires));
        }
    }
    let is_owner = status
        .humans
        .iter()
        .any(|human| human.is_you && human.is_owner);
    let mut chats = status.humans.iter().filter_map(|human| human.chat.as_ref());
    if chats.any(|chat| chat.unread > 0) {
        let hint = "`murmur person read <name>` shows what a person wrote to you.";
        text += &format!("\n{}", look.hint(hint));
    }
    if is_owner {
        text += &format!(
            "\n{}",
            look.hint("Run `murmur invite <name>` to invite somebody.")
        );
    }
    text
}
