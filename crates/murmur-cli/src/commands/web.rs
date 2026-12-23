//! `murmur web`: the page for phones.

use murmur_core::Label;
use murmur_proto::{Reply, Request, Status};
use qrcode::{Color, EcLevel, QrCode};

use super::{Outcome, finish};
use crate::{CliError, Env, args::Web, daemon::Daemon, error::exit, look::duration, text::clean};

/// The standard asks for four empty modules around a code.
const MARGIN: usize = 4;

pub async fn run(env: &mut Env, command: Option<Web>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    match command.unwrap_or(Web::Status) {
        Web::Status => {
            let status = daemon.status().await?;
            show(env, &status)
        }
        Web::Enable => {
            let reply = daemon
                .perform(env, &Request::SetWeb { enabled: true })
                .await?;
            let address = daemon.status().await?.web.unwrap_or_default();
            let done = format!(
                "The mobile page is on: {}\n  Pair a phone with `murmur web pair`.",
                clean(&address)
            );
            finish(env, &reply, &done)
        }
        Web::Disable => {
            let reply = daemon
                .perform(env, &Request::SetWeb { enabled: false })
                .await?;
            finish(
                env,
                &reply,
                "The mobile page is off. Paired phones stay paired.",
            )
        }
        Web::Pair => pair(env, &mut daemon).await,
        Web::Devices => {
            let phones = daemon.status().await?.phones;
            if env.json {
                env.print_json(&serde_json::json!({ "phones": phones }))?;
            } else if phones.is_empty() {
                env.print("No phones are paired. Pair one with `murmur web pair`.")?;
            } else {
                let names: Vec<_> = phones.iter().map(Label::as_str).collect();
                let hint = env
                    .look()
                    .hint("Remove one with `murmur web revoke <phone>`.");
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

fn show(env: &mut Env, status: &Status) -> Outcome {
    if env.json {
        env.print_json(&serde_json::json!({ "web": status.web, "phones": status.phones }))?;
        return Ok(exit::OK);
    }
    let text = match &status.web {
        Some(address) => format!(
            "The mobile page is on: {}\nPaired phones: {}\n",
            clean(address),
            status.phones.len()
        ),
        None => "The mobile page is off. Turn it on with `murmur web enable`.".into(),
    };
    env.print(&text)?;
    Ok(exit::OK)
}

async fn pair(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let reply = daemon.request(env, &Request::PairPhone).await?;
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let Reply::PairCode { url, expires } = reply else {
        return Err(CliError::UnexpectedReply);
    };
    let mut text = String::new();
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
    let left = expires.saturating_sub((env.now)()) / 1000;
    text += &format!(
        "It works once and expires in {}. Do not share it.\n",
        duration(left)
    );
    env.print(&text)?;
    Ok(exit::OK)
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
