//! The address of a private network's server, such as Headscale.

use std::net::Ipv6Addr;

use super::install::fetcher;
use crate::{
    CliError, Env,
    check::Fetcher,
    text::{clean, fit},
};

/// Seconds. The server only has to send a short public key.
const LIMIT: &str = "8";
/// Every server for the Tailscale client answers this, and refuses clients
/// that are too old. The number is higher than any version so far.
const KEY: &str = "/key?v=9999";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    /// Without a slash at the end.
    pub url: String,
    pub encrypted: bool,
}

/// Reads what a person types. Without a scheme it means https.
pub fn parse(typed: &str) -> Result<Server, CliError> {
    let refuse = |why| Err(CliError::ServerAddress(why));
    let typed = typed.trim();
    if typed.is_empty() {
        return refuse("it is empty");
    }
    let (scheme, rest) = typed.split_once("://").unwrap_or(("https", typed));
    let encrypted = match scheme.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return refuse("it must start with https://"),
    };
    if rest.contains('@') {
        return refuse("it contains a user name or password, which does not belong in it");
    }
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    if rest.contains(['/', '?', '#']) {
        return refuse("it must end after the server's name and port, without a path");
    }
    let (host, port) = match rest.strip_prefix('[') {
        Some(inner) => {
            let Some((address, port)) = inner.split_once(']') else {
                return refuse("it has a [ without a ]");
            };
            if address.parse::<Ipv6Addr>().is_err() {
                return refuse("the part between [ and ] is not an IPv6 address");
            }
            (&rest[..address.len() + 2], port)
        }
        None => {
            let (host, port) = rest.split_at(rest.find(':').unwrap_or(rest.len()));
            let labels = host.strip_suffix('.').unwrap_or(host).split('.');
            let valid = |label: &str| {
                !label.is_empty()
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            };
            if !labels.into_iter().all(valid) {
                return refuse("the server's name has characters that no such name can have");
            }
            (host, port)
        }
    };
    let good_port = port.is_empty()
        || port.strip_prefix(':').is_some_and(|number| {
            number.chars().all(|c| c.is_ascii_digit()) && number.parse().is_ok_and(|n: u16| n > 0)
        });
    if !good_port {
        return refuse("its port is not a number from 1 to 65535");
    }
    let scheme = if encrypted { "https" } else { "http" };
    let url = format!("{scheme}://{}{port}", host.to_ascii_lowercase());
    Ok(Server {
        url: murmur_tailnet::server_address(&url),
        encrypted,
    })
}

/// Asks the server for its public key, so that a wrong address is noticed
/// before the client leaves its current network.
pub fn reach(env: &mut Env, server: &Server) -> Result<(), CliError> {
    let Some(fetcher) = fetcher(env) else {
        env.note("The address was not tried first, because curl and wget are both missing.");
        return Ok(());
    };
    env.note(&format!("Trying {} ...", server.url));
    let url = format!("{}{KEY}", server.url);
    let ran = match fetcher {
        Fetcher::Curl => {
            // Square brackets are part of an address, not a pattern.
            let mut args = vec!["-sS", "--globoff", "--max-time", LIMIT];
            args.extend(["--max-filesize", "65536", "--proto"]);
            args.push(if server.encrypted { "=https" } else { "=http" });
            args.push(&url);
            env.system.run("curl", &args)
        }
        Fetcher::Wget => {
            let limit = format!("--timeout={LIMIT}");
            let args = [
                "-nv",
                "--tries=1",
                "--max-redirect=0",
                &limit,
                "-O",
                "-",
                &url,
            ];
            env.system.run("wget", &args)
        }
    };
    let failed = |detail: String| CliError::ServerUnreachable {
        server: server.url.clone(),
        detail,
    };
    let ran = ran.map_err(|error| failed(error.to_string()))?;
    let answer: Option<serde_json::Value> = serde_json::from_str(&ran.stdout).ok();
    if answer.is_some_and(|answer| answer["publicKey"].is_string()) {
        return Ok(());
    }
    // The rest explains how to use curl.
    let said = ran.stderr.trim().lines().next().unwrap_or_default();
    Err(failed(if ran.success || said.is_empty() {
        "something answers there, but it is not such a server".into()
    } else {
        fit(&clean(said), 200)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(typed: &str) -> String {
        parse(typed).unwrap().url
    }

    #[test]
    fn addresses_get_one_form() {
        for typed in [
            "https://head.example",
            " HTTPS://Head.Example/ ",
            "head.example",
        ] {
            assert_eq!(url(typed), "https://head.example");
        }
        assert_eq!(url("head.example:8443"), "https://head.example:8443");
        assert_eq!(url("https://[fd7a::1]:8080/"), "https://[fd7a::1]:8080");
        assert_eq!(
            url("https://login.tailscale.com"),
            murmur_tailnet::TAILSCALE_SERVER
        );
        let plain = parse("http://10.0.0.1:8080").unwrap();
        assert!(!plain.encrypted);
        assert_eq!(plain.url, "http://10.0.0.1:8080");
    }

    #[test]
    fn everything_else_is_refused_without_repeating_it() {
        for typed in [
            "",
            "https://",
            "ftp://head.example",
            "file:///etc/passwd",
            "https://ana:hunter2@head.example",
            "ana:hunter2@head.example",
            "https://head.example/web",
            "https://head.example/?a=b",
            "https://head.example#x",
            "https://head example",
            "https://head.example\n--operator=x",
            "https://-head.example",
            "--auth-key=x",
            "https://head.example:",
            "https://head.example:0",
            "https://head.example:+80",
            "https://head.example:99999",
            "https://head.example:80:80",
            "https://[fd7a::1",
            "https://[head]",
            "https://[fd7a::1]x",
            "https://höad.example",
            "https://head.example\\@evil.example",
            "https://a..b",
        ] {
            let error = parse(typed).unwrap_err();
            assert!(!format!("{error:?}").contains("hunter2"), "{typed:?}");
        }
    }
}
