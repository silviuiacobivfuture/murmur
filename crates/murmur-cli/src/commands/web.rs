//! `murmur web`: which machine serves the page, moving it, and the devices that are signed
//! in there.

mod devices;
mod picture;

use std::time::Duration;

use murmur_core::Label;
use murmur_proto::{AppAsk, PageAsk, PageInfo, PageMachine, Request, Status};
use tokio::time::sleep;

use self::{
    devices::{devices, new},
    picture::qr,
};
use super::{NO_ROOM, Outcome, finish};
use crate::{
    CliError, Env,
    args::{Switch, Web},
    check::{self, Check},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::clean,
};

pub async fn run(env: &mut Env, command: Option<Web>) -> Outcome {
    let command = command.unwrap_or(Web::Status);
    match command {
        // Before the daemon is asked, since it has nothing to say about it.
        Web::Pair => {
            return Err(gone(
                "a device needs no code any more",
                "open the page on the device and type the password of murmur there; `murmur web \
                 phone` shows the address"
                    .into(),
            ));
        }
        Web::Revoke { rest } => {
            let device = rest.first().map_or("<device>", String::as_str);
            return Err(gone(
                "this command has another name",
                format!("run `murmur web end {device}`"),
            ));
        }
        _ => {}
    }
    let mut daemon = Daemon::connect(env).await?;
    match command {
        Web::Status | Web::Pair | Web::Revoke { .. } => {
            let status = daemon.status().await?;
            let status = Box::pin(settled(&mut daemon, status)).await;
            show(env, &status).await
        }
        Web::Enable => {
            let request = Request::SetWeb { enabled: true };
            let reply = daemon.perform(env, &request).await?;
            let status = daemon.status().await?;
            let address = page(&status).cloned().unwrap_or_default();
            let done = format!(
                "The web page is on: {}\n  `murmur web phone` shows the address to a phone.",
                clean(&address)
            );
            finish(env, &reply, &done)
        }
        Web::Disable => {
            let request = Request::SetWeb { enabled: false };
            let reply = daemon.perform(env, &request).await?;
            let done = "The web page is off. Devices stay signed in until it is on again.";
            finish(env, &reply, done)
        }
        Web::App { state } => {
            let enabled = state == Switch::On;
            let request = Request::App(AppAsk::Set { enabled });
            let reply = daemon.perform(env, &request).await?;
            let done = match enabled {
                true => "The page gets https on all machines that can serve it.",
                false => "The page has only http again.",
            };
            finish(env, &reply, done)
        }
        Web::Phone => phone(env, &mut daemon).await,
        Web::Move { machine, .. } => move_to(env, &mut daemon, machine).await,
        Web::Never { machine, off } => {
            let machine: Label = machine.parse()?;
            let done = match off {
                true => format!("{machine} may serve the page again."),
                false => format!("{machine} never serves the page now. It still leads there."),
            };
            let never = !off;
            let request = Request::Page(PageAsk::Never { machine, never });
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, &done)
        }
        Web::Devices => devices(env, &daemon.status().await?),
        Web::Known { device } => {
            let status = daemon.status().await?;
            let new = status.roles.page.iter().flat_map(|page| &page.new);
            let found = new.clone().find(|one| one.name.as_str() == device);
            let device = found.map(|one| one.device).ok_or(CliError::Usage {
                message: format!("there is no new sign-in of a device {}", clean(&device)),
                fix: "run `murmur web devices` to see them".into(),
            })?;
            let request = Request::Page(PageAsk::Known { device });
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, "murmur says no more about this sign-in.")
        }
        Web::End { device, yes, .. } => {
            let (question, request, done) = match device {
                Some(device) => {
                    let phone: Label = device.parse()?;
                    (
                        format!("Sign out {phone}?"),
                        Request::RevokePhone {
                            phone: phone.clone(),
                        },
                        format!("{phone} is signed out on all machines."),
                    )
                }
                None => (
                    "Sign out all devices?".into(),
                    Request::Page(PageAsk::EndAll { keep: None }),
                    "All devices are signed out. Each of them needs the password again.".into(),
                ),
            };
            env.confirm(&question, yes.yes)?;
            let reply = daemon.perform(env, &request).await?;
            let hint = "If somebody else was signed in, change the password: `murmur password`.";
            finish(env, &reply, &format!("{done}\n  {hint}"))
        }
    }
}

fn gone(message: &str, fix: String) -> CliError {
    CliError::Usage {
        message: message.into(),
        fix,
    }
}

/// For `murmur main`, which was a command before 0.9.
pub fn no_main(typed: &[String]) -> CliError {
    let fix = match typed {
        [machine] if machine != "order" => format!("run `murmur web move {machine}`"),
        [] => "run `murmur web` to see which machine serves the page".into(),
        _ => "murmur finds the next machine by itself; `murmur web never <machine>` leaves one out"
            .into(),
    };
    gone("there is no main machine any more", fix)
}

/// Where the page is.
fn page(status: &Status) -> Option<&String> {
    status.web.as_ref().or(status.roles.page_url.as_ref())
}

async fn move_to(env: &mut Env, daemon: &mut Daemon, machine: Option<String>) -> Outcome {
    let to: Option<Label> = machine.map(|name| name.parse()).transpose()?;
    let request = Request::Page(PageAsk::Move { to: to.clone() });
    let reply = daemon.perform(env, &request).await?;
    let done = match to {
        Some(to) => format!(
            "{to} serves the page from now on. Open pages go there by themselves within seconds. \
             If {to} is away, another machine serves it until {to} is back."
        ),
        None => "murmur picks the machine for the page again.".into(),
    };
    finish(env, &reply, &done)
}

/// How often to ask again: the tailnet answers in a moment, and a page behind a
/// firewall that drops only after seconds.
const TRIES: (u32, u32) = (5, 16);
const ASK_AGAIN: Duration = Duration::from_millis(300);

/// The daemon looks at the tailnet when it is asked, so the first status may
/// come without what it finds. This waits for it, but not for an older daemon.
pub(super) async fn settled(daemon: &mut Daemon, status: Status) -> Status {
    let mut latest = status;
    for tried in 0..TRIES.1 {
        let elsewhere = latest.web.is_none() && latest.roles.page_url.is_some();
        let waits = match &latest.reach {
            None => tried < TRIES.0 && page(&latest).is_some(),
            Some(reach) => elsewhere && reach.page.is_none(),
        };
        if !waits {
            break;
        }
        sleep(ASK_AGAIN).await;
        match daemon.status().await {
            Ok(status) => latest = status,
            Err(_) => break,
        }
    }
    latest
}

/// What stands between a phone and the page.
fn diagnose(env: &mut Env, status: &Status) -> Vec<Check> {
    let shields_up = check::shields_up(env);
    check::phones(status, shields_up, &env.host, &env.look())
}

async fn show(env: &mut Env, status: &Status) -> Outcome {
    let checks = match page(status) {
        Some(_) => diagnose(env, status),
        None => Vec::new(),
    };
    if env.json {
        env.print_json(&serde_json::json!({
            "web": status.web, "page_url": status.roles.page_url, "page": status.roles.page,
            "devices": status.devices, "visits": status.visits, "checks": checks,
        }))?;
        return Ok(exit::OK);
    }
    if status.room.is_none() {
        env.print(NO_ROOM)?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let info = status.roles.page.clone().unwrap_or_default();
    if !info.on && page(status).is_none() {
        env.print("The web page is off. Turn it on with `murmur web enable`.")?;
        return Ok(exit::OK);
    }
    let mut text = match (page(status), info.nobody()) {
        (Some(address), _) => {
            let machine = info
                .machine
                .as_ref()
                .map_or("another machine", Label::as_str);
            format!(
                "{}\n{}",
                look.paint(Tone::Code, &clean(address)),
                serves(&look, &info, machine)
            )
        }
        (None, why) => why.unwrap_or("The page starts.").to_owned(),
    };
    text += "\n\n";
    text += &look.heading("Your machines");
    for machine in &info.machines {
        text += &row(&look, machine, &info);
    }
    text += &format!("\n{}", signed_in(&look, status));
    if !checks.is_empty() {
        text += &format!("\n{}\n", check::view(&look, &checks));
    }
    text += "\n";
    text += &look.hint(
        "Each address works: it leads to the machine that serves the page. `murmur web move \
         <machine>` moves the page, and `murmur web phone` shows the address to a phone.",
    );
    env.print(&text)?;
    Ok(exit::OK)
}

fn serves(look: &Look, info: &PageInfo, machine: &str) -> String {
    let since = info.since.map(|at| format!(" for {}", look.since(at)));
    let why = match &info.picked {
        Some(picked) if picked.as_str() == machine => "You picked it.".into(),
        Some(picked) => format!("You picked {picked}, which is not there. It gets the page back."),
        None => "murmur picked it.".into(),
    };
    format!("{machine} serves it{}. {why}", since.unwrap_or_default())
}

fn row(look: &Look, machine: &PageMachine, info: &PageInfo) -> String {
    let (tone, state) = if info.machine.as_ref() == Some(&machine.name) {
        (Tone::Good, "serves the page")
    } else if !machine.online {
        (Tone::Quiet, "is away")
    } else if machine.never {
        (Tone::Quiet, "leads there, and never serves it")
    } else if !machine.able {
        (Tone::Warn, "cannot start the page")
    } else {
        (Tone::Quiet, "leads there")
    };
    let name = look.paint(Tone::Strong, &format!("{:<14}", machine.name.as_str()));
    let url = machine.url.as_deref().map(clean).unwrap_or_default();
    let url = look.paint(Tone::Code, &url);
    format!("  {name} {}  {url}\n", look.paint(tone, state))
}

fn signed_in(look: &Look, status: &Status) -> String {
    let count = status.phones.len();
    let mut text = match count {
        0 => {
            "No device is signed in. Open the address on one, and type the password there.\n".into()
        }
        1 => "1 device is signed in. `murmur web devices` shows it.\n".into(),
        count => format!("{count} devices are signed in. `murmur web devices` lists them.\n"),
    };
    for one in status.roles.page.iter().flat_map(|page| &page.new) {
        text += &format!("{}\n", look.paint(Tone::Warn, &new(look, one)));
    }
    text
}

/// A page that is off is offered, so a person is asked instead of sent away.
async fn offer_page(env: &mut Env, daemon: &mut Daemon) -> Result<(), CliError> {
    let status = daemon.status().await?;
    if !env.can_ask() || status.roles.page.as_ref().is_some_and(|page| page.on) {
        return Ok(());
    }
    env.note("The web page is off.");
    env.weigh(
        &["You see your agents and answer them from your phone."],
        &["Your other devices on the tailnet can reach the page. It asks each for your password."],
        "yes. `murmur web disable` turns it off again.",
    );
    if !env.agree("Turn it on now?", true, "`murmur web enable` first")? {
        return Err(CliError::Declined);
    }
    let on = Request::SetWeb { enabled: true };
    daemon.perform(env, &on).await.map(|_| ())
}

async fn phone(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    offer_page(env, daemon).await?;
    let status = daemon.status().await?;
    let status = Box::pin(settled(daemon, status)).await;
    let Some(url) = page(&status).cloned() else {
        return show(env, &status).await;
    };
    if env.json {
        env.print_json(&serde_json::json!({ "url": url }))?;
        return Ok(exit::OK);
    }
    let mut text = String::new();
    // Before the phone tries: a phone outside the tailnet shows only a blank page.
    let checks = diagnose(env, &status).into_iter();
    let in_the_way: Vec<_> = checks.filter(|check| check.lost.is_some()).collect();
    if !in_the_way.is_empty() {
        text += &format!("{}\n", check::view(&env.look(), &in_the_way));
    }
    // Nothing can scan a code from a pipe, and a wrapped one cannot be read.
    if let Some(width) = env.width {
        match qr(&url, env.out_color) {
            Some((code, size)) if size <= width => {
                text +=
                    "Point the camera of the phone at this. The phone must be on your tailnet.\n\n";
                text += &code;
            }
            _ => text += "This terminal is too narrow for the picture. Open this on the phone:\n",
        }
        text.push('\n');
    }
    text += &format!("{}\n", clean(&url));
    text += "Type the password of murmur there. The phone then stays signed in.\n";
    env.print(&text)?;
    Ok(exit::OK)
}
