//! Where a Plane is, read from what somebody copied from their browser. The same
//! rules as in the window and on the page.

use murmur_proto::Failure;

/// The first words of a path that are no workspace.
const NO_WORKSPACE: [&str; 12] = [
    "settings",
    "profile",
    "login",
    "sign-in",
    "sign-up",
    "accounts",
    "god-mode",
    "api",
    "create-workspace",
    "invitations",
    "onboarding",
    "workspace-invitations",
];

/// The address of Plane and the workspace, from that of any of its pages.
pub fn read(typed: &str) -> Result<(String, String), Failure> {
    let refused = |message: &str, why: String, fix: &str| Failure {
        code: "plane.address".into(),
        message: message.into(),
        why,
        fix: fix.into(),
    };
    let copy = "copy it from the browser while your Plane is open, such as \
                https://plane.example.com/shop/projects";
    let text = typed.trim();
    if text.is_empty() {
        let why = "murmur has to know which Plane it is";
        return Err(refused("the address is missing", why.into(), copy));
    }
    let (scheme, rest) = match text.split_once("://") {
        Some((scheme, rest)) => (scheme.to_lowercase(), rest),
        None => ("https".into(), text),
    };
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if !matches!(scheme.as_str(), "http" | "https") || !is_host(host) {
        let why = "it begins with the name of a server, and has no account in it";
        return Err(refused(
            "this is not the address of a page",
            why.into(),
            copy,
        ));
    }
    let address = format!("{scheme}://{}", host.to_lowercase());
    match path.split('/').find(|word| !word.is_empty()) {
        Some(word) if !NO_WORKSPACE.contains(&word) => Ok((address, word.to_owned())),
        _ => Err(refused(
            "the name of your workspace is missing",
            format!("it is the first word after the address, such as shop in {address}/shop"),
            "open your projects in Plane, and copy the address then",
        )),
    }
}

/// A name or an address, with a port or without. Never with an account.
fn is_host(host: &str) -> bool {
    let (name, port) = match host.rsplit_once(':') {
        // The colon is part of an address of version 6.
        Some((_, after)) if after.ends_with(']') => (host, None),
        Some((name, port)) => (name, Some(port)),
        None => (host, None),
    };
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_');
    let inner = name.strip_prefix('[').and_then(|it| it.strip_suffix(']'));
    let is_fine = match inner {
        Some(inner) => inner.parse::<std::net::Ipv6Addr>().is_ok(),
        None => !name.is_empty() && name.chars().all(is_name),
    };
    is_fine && port.is_none_or(|port| port.parse::<u16>().is_ok())
}

/// The cloud has another address for programs than for people.
pub fn page(address: &str, path: &str) -> String {
    let address = address.replace("//api.plane.so", "//app.plane.so");
    format!("{address}/{path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_of_any_page_is_enough() {
        let both = |address: &str, workspace: &str| Ok((address.to_owned(), workspace.to_owned()));
        assert_eq!(
            read(" plane.example.com/shop/projects/1/issues "),
            both("https://plane.example.com", "shop")
        );
        assert_eq!(
            read("http://[::1]:80/shop?a=b"),
            both("http://[::1]:80", "shop")
        );
        for typed in [
            "",
            "https://plane.example.com",
            "https://plane.example.com/settings/profile",
            "javascript:alert(1)",
            "https://ann:pw@plane.example.com/shop",
            "ftp://plane.example.com/shop",
        ] {
            assert!(read(typed).is_err(), "{typed}");
        }
        assert_eq!(
            page("https://api.plane.so", "shop/settings/members"),
            "https://app.plane.so/shop/settings/members"
        );
    }
}
