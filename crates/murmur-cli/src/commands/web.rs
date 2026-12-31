//! `murmur web`: the page for phones and browsers.

use std::time::Duration;

use murmur_core::Label;
use murmur_proto::{AppAsk, Reply, Request, Status};
use qrcode::{Color, EcLevel, QrCode};

use tokio::time::sleep;

use super::{Outcome, finish, success};
use crate::{
    CliError, Env,
    args::{Switch, Web},
    check::{self, Check},
    daemon::Daemon,
    error::exit,
    look::duration,
    text::clean,
};

/// The standard asks for four empty modules around a code.
const MARGIN: usize = 4;
const LOOK_AGAIN: Duration = Duration::from_millis(500);

pub async fn run(env: &mut Env, command: Option<Web>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    match command.unwrap_or(Web::Status) {
        Web::Status => {
            let status = daemon.status().await?;
            let status = Box::pin(settled(&mut daemon, status)).await;
            show(env, &status).await
        }
        Web::Enable => {
            let reply = turn(env, &mut daemon, true).await?;
            let status = daemon.status().await?;
            let address = page(&status).cloned().unwrap_or_default();
            let done = format!(
                "The web page is on: {}\n  Pair a phone with `murmur web pair`.",
                clean(&address)
            );
            finish(env, &reply, &done)
        }
        Web::Disable => {
            let reply = turn(env, &mut daemon, false).await?;
            finish(
                env,
                &reply,
                "The web page is off. Paired devices stay paired.",
            )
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
        Web::Pair => pair(env, &mut daemon).await,
        Web::Devices => {
            let Status {
                phones, devices, ..
            } = daemon.status().await?;
            if env.json {
                env.print_json(&serde_json::json!({ "phones": phones, "devices": devices }))?;
            } else if phones.is_empty() {
                env.print("No devices are paired. Pair a phone with `murmur web pair`.")?;
            } else {
                let look = env.look();
                let line = |phone: &Label| {
                    let Some(device) = devices.iter().find(|one| one.name == *phone) else {
                        return phone.to_string();
                    };
                    let ago = look.since(device.since);
                    // Shows one that somebody let in without the Human.
                    let through = device.through.as_ref();
                    let through = through.map_or_else(String::new, |by| format!(" through {by}"));
                    format!("{phone}  paired {ago} ago{through}")
                };
                let names: Vec<_> = phones.iter().map(line).collect();
                let hint = env
                    .look()
                    .hint("Remove one with `murmur web revoke <device>`.");
                env.print(&format!("{}\n{hint}", names.join("\n")))?;
            }
            Ok(exit::OK)
        }
        Web::Revoke { phone, yes } => {
            let phone: Label = phone.parse()?;
            env.confirm(&format!("Remove the access of {phone}?"), yes.yes)?;
            let request = Request::RevokePhone {
                phone: phone.clone(),
            };
            let reply = daemon.perform(env, &request).await?;
            finish(env, &reply, &format!("{phone} no longer has access."))
        }
    }
}

async fn turn(env: &mut Env, daemon: &mut Daemon, enabled: bool) -> Result<Reply, CliError> {
    daemon.perform(env, &Request::SetWeb { enabled }).await
}

/// Where the page is. Only the main machine serves it.
fn page(status: &Status) -> Option<&String> {
    status.web.as_ref().or(status.roles.page_url.as_ref())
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

/// What stands in the way now, and the state of each phone. Called in a box: a
/// status is large, and the futures of all commands lie in one another.
async fn found(env: &mut Env, daemon: &mut Daemon) -> Result<(Vec<Check>, Vec<String>), CliError> {
    let status = daemon.status().await?;
    let status = settled(daemon, status).await;
    Ok((diagnose(env, &status), states(&status)))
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
            "web": status.web, "page_url": status.roles.page_url, "phones": status.phones,
            "visits": status.visits, "checks": checks,
        }))?;
        return Ok(exit::OK);
    }
    let found = match checks.is_empty() {
        true => String::new(),
        false => format!("\n\n{}", check::view(&env.look(), &checks)),
    };
    let text = match (&status.web, page(status)) {
        (Some(address), _) => {
            let names: Vec<_> = status.phones.iter().map(Label::as_str).collect();
            let paired = match names.as_slice() {
                [] => "none. Pair a phone with `murmur web pair`.".into(),
                names => names.join(", "),
            };
            let address = clean(address);
            format!("The web page is on: {address}\nPaired devices: {paired}{found}")
        }
        (None, Some(address)) => {
            let machine = status.page_machine();
            let on = machine.map_or_else(|| "another machine".into(), |it| it.name.to_string());
            format!(
                "The web page is on {on}: {}\nOnly your main machine serves it. Pair a phone \
                 with `murmur web pair`.{found}",
                clean(address)
            )
        }
        (None, None) => "The web page is off. Turn it on with `murmur web enable`.".into(),
    };
    env.print(&text)?;
    Ok(exit::OK)
}

/// Pairing needs the page, so a person is asked instead of sent away.
async fn offer_page(env: &mut Env, daemon: &mut Daemon) -> Result<(), CliError> {
    if !env.can_ask() || page(&daemon.status().await?).is_some() {
        return Ok(());
    }
    env.note("The web page is off, and a phone can only be paired while it is on.");
    env.weigh(
        &["You see your agents and answer them from your phone."],
        &["Your other devices on the tailnet can reach the page. Each must be paired first."],
        "yes. `murmur web disable` turns it off again.",
    );
    if !env.agree("Turn it on now?", true, "`murmur web enable` first")? {
        return Err(CliError::Declined);
    }
    turn(env, daemon, true).await.map(|_| ())
}

async fn pair(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    offer_page(env, daemon).await?;
    let reply = daemon.request(env, &Request::PairPhone).await?;
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let Reply::PairCode { url, expires } = reply else {
        return Err(CliError::UnexpectedReply);
    };
    let mut text = String::new();
    // Before the phone tries: a phone outside the tailnet shows only a blank page.
    let (checks, before) = Box::pin(found(env, daemon)).await?;
    let in_the_way: Vec<_> = checks
        .into_iter()
        .filter(|check| check.lost.is_some())
        .collect();
    if !in_the_way.is_empty() {
        text += &format!("{}\n", check::view(&env.look(), &in_the_way));
    }
    // Nothing can scan a code from a pipe, and a wrapped one cannot be read.
    if let Some(width) = env.width {
        match qr(&url, env.out_color) {
            Some((code, size)) if size <= width => {
                text += "Scan this with the phone's camera. The phone must be on your tailnet.\n\n";
                text += &code;
            }
            _ => text += "This terminal is too narrow for the QR code. Open this on the phone:\n",
        }
        text.push('\n');
    }
    text += &format!("{}\n", clean(&url));
    // Rounded up, since a moment has passed already.
    let left = expires.saturating_sub((env.now)()).div_ceil(60_000) * 60;
    text += &format!(
        "It works once and expires in {}. Do not share it.\n",
        duration(left)
    );
    env.print(&text)?;
    if env.can_ask() && env.width.is_some() {
        Box::pin(wait(env, daemon, expires, before)).await?;
    }
    Ok(exit::OK)
}

/// Says what becomes of the code, and why nothing happens if nothing does.
async fn wait(
    env: &mut Env,
    daemon: &mut Daemon,
    expires: u64,
    mut told: Vec<String>,
) -> Result<(), CliError> {
    env.note("Waiting for the phone. Ctrl+C stops waiting; the code keeps working.");
    let start = (env.now)();
    let known = daemon.status().await?.phones;
    let mut arrived = false;
    while (env.now)() < expires {
        let status = daemon.status().await?;
        if let Some(phone) = status.phones.iter().find(|phone| !known.contains(phone)) {
            let line = success(env, &format!("{phone} is paired."));
            return env.print(&line);
        }
        if !arrived && let Some(visit) = status.visits.iter().find(|visit| visit.at >= start) {
            arrived = true;
            let address = visit.address;
            env.note(&format!(
                "A device ({address}) opened the page. Confirm on it to pair it."
            ));
        }
        // Each change once: a phone came into the tailnet, or left it.
        let now = states(&status);
        if !arrived && status.reach.is_some() && now != told {
            let checks = check::phones(&status, None, &env.host, &env.err_look());
            env.note(&check::view(&env.err_look(), &checks));
            told = now;
        }
        sleep(LOOK_AGAIN).await;
    }
    env.note("The code has expired. Run `murmur web pair` for a new one.");
    Ok(())
}

/// What changes when a phone comes or goes, without the times.
fn states(status: &Status) -> Vec<String> {
    let Some(reach) = &status.reach else {
        return Vec::new();
    };
    let phones = reach.phones.iter().flatten();
    let mut all: Vec<_> = phones
        .map(|one| format!("{} {:?}", one.name, one.state))
        .collect();
    all.push(format!("{:?}", reach.page));
    all
}

/// A QR code with two rows of modules per line, and its width in columns.
fn qr(url: &str, color: bool) -> Option<(String, usize)> {
    let code = QrCode::with_error_correction_level(url, EcLevel::L).ok()?;
    let size = code.width() + 2 * MARGIN;
    let dark = |x: usize, y: usize| {
        let inside = MARGIN..MARGIN + code.width();
        inside.contains(&x) && inside.contains(&y) && code[(x - MARGIN, y - MARGIN)] == Color::Dark
    };
    let mut text = String::new();
    for y in (0..size).step_by(2) {
        let row = (0..size).map(|x| match (dark(x, y), dark(x, y + 1)) {
            // Drawn in the light colour, as most terminals are dark.
            (false, false) => '█',
            (false, true) => '▀',
            (true, false) => '▄',
            (true, true) => ' ',
        });
        let row: String = row.collect();
        if color {
            // Fixed colours, so the code is dark on light under any theme.
            text += &format!("\x1b[97;40m{row}\x1b[0m\n");
        } else {
            text += &format!("{row}\n");
        }
    }
    Some((text, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_square_and_has_a_margin() {
        let (text, size) = qr("https://desk.example.ts.net:8443/pair#abcdef", false).unwrap();
        let lines: Vec<Vec<char>> = text.lines().map(|line| line.chars().collect()).collect();
        assert!(lines.iter().all(|line| line.len() == size));
        assert_eq!(lines.len(), size.div_ceil(2));
        for line in &lines[..2] {
            assert!(line.iter().all(|c| *c == '█'));
        }
        assert!(lines.iter().all(|line| line[..4] == ['█'; 4]));
        // The top left finder pattern: seven dark modules, then a light one.
        let top: String = lines[2][4..12].iter().collect();
        assert_eq!(top, " ▄▄▄▄▄ █");
    }
}
