//! `--on MACHINE`: the same commands for another machine of the Human. That machine
//! decides, checks the PIN itself and says what happens first.

use std::fmt;

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::{ControlAsk, ControlReply, LocalAsk, LocalReply, Reply, Request, Secret};

use super::{Outcome, finish};
use crate::{
    CliError, Env, args,
    daemon::{Daemon, this_machine},
    error::exit,
    look::Tone,
    text::{clean, clean_lines},
};

/// Whose settings a sentence is about, at its beginning.
pub struct Place(Option<Label>);

impl Place {
    pub fn of(env: &Env) -> Self {
        Self(env.on.clone())
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(machine) => write!(f, "{machine}"),
            None => f.write_str("This machine"),
        }
    }
}

/// Has the command be for another machine. The own name means this one.
pub async fn set(env: &mut Env, on: Option<String>) -> Result<(), CliError> {
    let Some(on) = on else { return Ok(()) };
    let machine: Label = on.parse()?;
    env.on = Some(machine);
    let status = Daemon::connect(env).await?.status().await?;
    if this_machine(&status) == env.on.as_ref() {
        env.on = None;
    }
    Ok(())
}

pub fn not_there() -> CliError {
    CliError::Usage {
        message: "this cannot be done for another machine".into(),
        fix: "leave out --on".into(),
    }
}

/// Sends `request` to that machine, and asks for what it wants to know first.
pub async fn carry_out(
    daemon: &mut Daemon,
    env: &mut Env,
    machine: Label,
    request: &Request,
) -> Result<Reply, CliError> {
    if request.control().is_none() {
        return Err(not_there());
    }
    let mut sure = env.sure;
    let mut password: Option<Secret> = None;
    loop {
        let ask = Request::Control(ControlAsk::Do {
            machine: machine.clone(),
            room: env.room.clone(),
            change: Box::new(request.clone()),
            sure,
            password: password.clone(),
        });
        match daemon.here(env, &ask).await {
            Ok(Reply::Control(ControlReply::Done { answer })) => return Ok(*answer),
            Ok(Reply::Control(ControlReply::Warns { lines })) if !sure => {
                env.note(&clean_lines(&lines.join("\n")));
                env.confirm("Go on?", false)?;
                sure = true;
            }
            Ok(reply) => return Ok(reply),
            Err(CliError::Client(ClientError::Refused(failure)))
                if failure.code == "control.password_needed" && password.is_none() =>
            {
                env.note(&format!("{}. {}.", failure.message, failure.why));
                let typed = env.pin("Password of the room: ")?;
                password = typed.filter(|typed| !typed.0.is_empty());
                if password.is_none() {
                    return Err(CliError::Client(ClientError::Refused(failure)));
                }
            }
            Err(error) => return Err(error),
        }
    }
}

/// What became of a change that is not done yet.
pub fn told(env: &Env, reply: &ControlReply) -> String {
    let look = env.look();
    let machine = Place::of(env);
    let text = match reply {
        ControlReply::Waits { .. } => format!(
            "{machine} is offline. The change waits on this machine for up to 7 days, and goes \
             there when {machine} is back. `murmur machines waiting` shows it."
        ),
        ControlReply::Trying { seconds, text, .. } => format!(
            "{} This machine looks for it there for {seconds} seconds. If it does not find it, \
             {machine} goes back by itself. `murmur machines` shows if {machine} is there.",
            clean(text)
        ),
        _ => String::new(),
    };
    look.commands(Tone::Plain, &text)
}

/// For what only the program on that machine can do.
pub async fn local(env: &mut Env, ask: LocalAsk) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    match daemon.request(env, &Request::Local(ask)).await? {
        Reply::Local(reply) => {
            let is_bad = reply.checks.iter().any(|check| check.level == "problem");
            if env.json {
                env.print_json(&reply)?;
            } else {
                let text = view(env, &reply);
                env.print(&text)?;
            }
            Ok(if is_bad { exit::FAILED } else { exit::OK })
        }
        reply => finish(env, &reply, "Done."),
    }
}

pub fn view(env: &Env, reply: &LocalReply) -> String {
    let look = env.look();
    let mut text = clean_lines(&reply.text);
    if !text.is_empty() {
        text.push('\n');
    }
    for check in &reply.checks {
        let (symbol, tone) = match check.level.as_str() {
            "ok" => ("✓", Tone::Good),
            "warning" => ("!", Tone::Warn),
            _ => ("✗", Tone::Bad),
        };
        let name = look.paint(Tone::Strong, &clean(&check.name));
        let mark = look.paint(tone, symbol);
        text += &format!("{mark} {name}  {}\n", clean(&check.found));
        for (label, more) in [("lost:", &check.lost), ("fix:", &check.fix)] {
            if let Some(more) = more {
                let label = look.paint(Tone::Quiet, label);
                text += &format!("    {label} {}\n", clean(more));
            }
        }
    }
    if reply.checks.iter().any(|check| check.can_repair) && !reply.begun {
        let place = Place::of(env);
        text += &look.hint(&format!(
            "murmur can repair some of this: `murmur doctor --fix --on {place}`."
        ));
    }
    if reply.begun {
        text += &format!(
            "murmur starts again on {} now. It is back in some seconds.\n",
            Place::of(env)
        );
    }
    text
}

/// `murmur join ROOM --on MACHINE`: the Human shows the password here.
pub async fn bring(env: &mut Env, args: args::Join) -> Outcome {
    let machine: Label = args.on.unwrap_or_default().parse()?;
    let into = args.room.unwrap_or_default();
    let name = args.entry.machine.map(|name| name.parse()).transpose()?;
    let password = env.password(args.entry.password_stdin)?;
    let mut daemon = Daemon::connect(env).await?;
    let ask = Request::Control(ControlAsk::Bring {
        machine: machine.clone(),
        into: into.clone(),
        name,
        password,
    });
    let reply = match daemon.here(env, &ask).await? {
        Reply::Control(ControlReply::Done { answer }) => *answer,
        reply => reply,
    };
    let done = format!("{machine} is in the room {into} now.");
    finish(env, &reply, &done)
}
