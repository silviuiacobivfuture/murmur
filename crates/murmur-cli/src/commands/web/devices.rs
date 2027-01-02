//! The devices that are signed in on the page.

use murmur_proto::{SignIn, Status};

use super::Outcome;
use crate::{
    Env,
    error::exit,
    look::{Look, Tone},
};

/// One that the Human said nothing about yet.
pub fn new(look: &Look, one: &SignIn) -> String {
    let SignIn {
        at,
        name,
        from,
        machine,
        ..
    } = one;
    format!(
        "! {name} signed in {} ago, from {from}, on {machine}. If that was you, run `murmur web \
         known {name}`. If not, run `murmur web end {name}`.",
        look.since(*at)
    )
}

pub fn devices(env: &mut Env, status: &Status) -> Outcome {
    let new_ones: Vec<_> = status
        .roles
        .page
        .iter()
        .flat_map(|page| &page.new)
        .collect();
    if env.json {
        env.print_json(&serde_json::json!({
            "phones": status.phones, "devices": status.devices, "new": new_ones,
        }))?;
        return Ok(exit::OK);
    }
    if status.devices.is_empty() {
        env.print("No device is signed in. Open the page on one, and type the password there.")?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let line = |device: &murmur_proto::Device| {
        let used = match device.used {
            Some(at) => format!("used {} ago", look.since(at)),
            None => "not used on this machine".into(),
        };
        // Shows one that somebody let in without the Human.
        let through = device.through.as_ref();
        let through = through.map_or_else(String::new, |by| format!(", through {by}"));
        let since = look.since(device.since);
        format!("{}  signed in {since} ago{through}, {used}", device.name)
    };
    let mut lines: Vec<_> = status.devices.iter().map(line).collect();
    lines.extend(
        new_ones
            .iter()
            .map(|one| look.paint(Tone::Warn, &new(&look, one))),
    );
    let hint = look.hint(
        "`murmur web end <device>` signs one out, and `murmur web end --all` all. One that is \
         not used for 30 days is signed out by itself.",
    );
    env.print(&format!("{}\n{hint}", lines.join("\n")))?;
    Ok(exit::OK)
}
