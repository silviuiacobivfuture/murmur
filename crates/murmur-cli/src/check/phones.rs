//! Why a phone does or does not reach the web page, as far as this machine can
//! tell.

use murmur_core::Diagnostic;
use murmur_proto::Status;
use murmur_tailnet::{Node, TailnetError};

use super::{Check, Host, Level};
use crate::look::Look;

const NAME: &str = "Phone";
const LOST: &str = "it cannot open the page";

/// `shields_up` is `None` if Tailscale does not say.
pub fn phones(
    status: &Status,
    tailnet: &Result<murmur_tailnet::Status, TailnetError>,
    shields_up: Option<bool>,
    host: &Host,
    look: &Look,
) -> Vec<Check> {
    let tailnet = match tailnet {
        Ok(tailnet) => tailnet,
        Err(error) => {
            let found = format!("{error}: {}", error.why());
            return vec![Check::bad("Tailscale", error.code(), found, error.fix())];
        }
    };
    let mut checks = Vec::new();
    if shields_up == Some(true) {
        checks.push(Check::bad(
            "Incoming",
            "tailnet.shields_up",
            "Tailscale blocks all incoming connections, also from phones",
            host.allow_incoming(),
        ));
    }
    let own = &tailnet.this;
    let is_phone = |node: &&Node| {
        // A tagged machine has no owner to compare with.
        let mine = !own.tags.is_empty() || node.owner == own.owner;
        mine && matches!(node.os.as_str(), "iOS" | "android")
    };
    let before = checks.len();
    checks.extend(
        tailnet
            .peers
            .iter()
            .filter(is_phone)
            .map(|node| phone(status, node, look)),
    );
    if checks.len() == before {
        checks.push(warning(
            "web.no_phone",
            "this machine sees no phone of yours in the tailnet",
            "install Tailscale on the phone and sign in with the same user as here",
        ));
    }
    checks
}

fn phone(status: &Status, node: &Node, look: &Look) -> Check {
    let name = name(node);
    let visit = status
        .visits
        .iter()
        .find(|visit| node.addresses.contains(&visit.address));
    if let Some(visit) = visit {
        let ago = look.since(visit.at);
        return Check::ok(NAME, true, format!("{name} reached the page {ago} ago"));
    }
    if !node.online {
        return warning(
            "web.phone_offline",
            format!("{name} is in your tailnet, but offline"),
            "open Tailscale on the phone and connect it",
        );
    }
    let port = status.web.as_deref().and_then(port).unwrap_or("47801");
    let check = warning(
        "web.not_reached",
        format!("{name} is online, but has not reached the page since it was turned on"),
        format!(
            "open the page's address on it. If it does not load, switch Tailscale off and on \
             again on the phone. If that does not help, log out of Tailscale there and in again: \
             an old login can look connected and reach nothing. Then allow TCP port {port} in \
             this machine's firewall and in your tailnet's access rules"
        ),
    );
    // Perhaps nobody has tried yet.
    Check {
        lost: None,
        ..check
    }
}

/// Phones often report "localhost" as their hostname.
fn name(node: &Node) -> &str {
    let dns = node.dns_name.as_deref();
    let first = dns.and_then(|name| name.split('.').next());
    first.unwrap_or(&node.hostname)
}

fn port(url: &str) -> Option<&str> {
    url.trim_end_matches('/')
        .rsplit_once(':')
        .map(|(_, port)| port)
}

fn warning(code: &'static str, found: impl Into<String>, fix: impl Into<String>) -> Check {
    Check {
        level: Level::Warning,
        lost: Some(LOST.into()),
        ..Check::bad(NAME, code, found, fix)
    }
}
