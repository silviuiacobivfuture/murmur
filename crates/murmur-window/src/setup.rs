//! Connecting Plane step by step. The key is only here, and only until it was
//! used or the view is left.

use murmur_core::Label;
use murmur_proto::{
    Failure, PlaneAsk, PlaneCheck, PlaneInfo, PlanePerson, PlaneProject, Reply, Secret,
};

use crate::kit::Refused;

/// What is asked about Plane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wish {
    Check,
    Connect,
    Projects,
}

/// The step in which the key is typed. Nothing after it stays without the key.
pub const KEY_STEP: usize = 3;

#[derive(Default)]
pub struct Setup {
    pub step: usize,
    pub typed: String,
    pub key: String,
    pub found: Option<PlaneCheck>,
    pub failure: Option<Failure>,
    pub busy: Option<Wish>,
    pub you: Option<PlanePerson>,
    /// The Human wants to use this account although it is their own.
    pub is_sure: bool,
    /// Another key for what is connected.
    pub again: bool,
    /// The machine that gets the key, if it is not this one.
    pub on: Option<Label>,
    /// What to do once the PIN was given.
    pub wants: Option<Wish>,
    pub projects: Option<Vec<PlaneProject>>,
    /// The step was just reached, so its field or button gets the focus.
    pub is_new: bool,
}

impl Setup {
    pub fn go(&mut self, step: usize) {
        (self.step, self.failure, self.is_new) = (step, None, true);
        if step <= KEY_STEP {
            (self.found, self.is_sure) = (None, false);
        }
    }

    /// A key for another machine. With a Plane that is connected already, only the key is
    /// left to do.
    pub fn for_machine(on: Option<Label>, plane: Option<&PlaneInfo>) -> Self {
        Self {
            step: if plane.is_some() { KEY_STEP } else { 0 },
            typed: plane.map_or_else(String::new, |now| page(&now.address, &now.workspace)),
            again: plane.is_some(),
            is_new: true,
            on,
            ..Self::default()
        }
    }

    /// Where the Human was stays, without what is secret or was found with it.
    pub fn leave(&mut self) {
        *self = Self {
            step: self.step.min(KEY_STEP),
            typed: std::mem::take(&mut self.typed),
            is_new: true,
            ..Self::default()
        };
    }

    /// Returns whether Plane is connected now.
    pub fn answered(&mut self, wish: Wish, result: Result<Reply, Failure>) -> bool {
        // The view was left meanwhile, or this was asked before.
        if self.busy.take() != Some(wish) {
            return wish == Wish::Connect && result.is_ok();
        }
        match (wish, result) {
            // The field gets the focus again, since something in it is wrong.
            (_, Err(failure)) => (self.failure, self.is_new) = (Some(failure), true),
            (Wish::Check, Ok(Reply::PlaneCheck(found))) => {
                self.go(KEY_STEP + 1);
                self.you = match found.people.as_slice() {
                    [one] => Some(one.clone()),
                    _ => None,
                };
                self.found = Some(found);
            }
            (Wish::Projects, Ok(Reply::PlaneProjects { projects })) => {
                self.projects = Some(projects);
            }
            (Wish::Connect, Ok(_)) => {
                *self = Self::default();
                return true;
            }
            _ => {}
        }
        false
    }

    pub fn ask(&self, wish: Wish) -> Option<PlaneAsk> {
        let key = || Secret(self.key.trim().to_owned());
        if wish == Wish::Projects {
            return Some(PlaneAsk::Projects);
        }
        let (address, workspace) = read(&self.typed).ok()?;
        Some(match wish {
            Wish::Connect => PlaneAsk::Connect {
                address,
                workspace,
                key: key(),
                you: self.you.clone(),
                own_account: self.is_sure,
            },
            _ => PlaneAsk::Check {
                address,
                workspace: Some(workspace),
                key: key(),
            },
        })
    }
}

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
pub fn read(typed: &str) -> Result<(String, String), Refused> {
    let refused = |what: &str, why: String| Refused {
        what: what.into(),
        why,
        instead: None,
    };
    let example = "Copy it from the browser while your Plane is open, such as \
                   https://plane.example.com/shop/projects";
    let text = typed.trim();
    if text.is_empty() {
        return Err(refused("The address is missing", example.into()));
    }
    let (scheme, rest) = match text.split_once("://") {
        Some((scheme, rest)) => (scheme.to_lowercase(), rest),
        None => ("https".into(), text),
    };
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if !matches!(scheme.as_str(), "http" | "https") || !is_host(host) {
        return Err(refused("This is not the address of a page", example.into()));
    }
    let address = format!("{scheme}://{}", host.to_lowercase());
    match path.split('/').find(|word| !word.is_empty()) {
        Some(word) if !NO_WORKSPACE.contains(&word) => Ok((address, word.to_owned())),
        _ => Err(refused(
            "The name of your workspace is missing",
            format!(
                "It is the first word after the address, such as shop in {address}/shop. Open \
                 your projects in Plane, and copy the address then."
            ),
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
    let is_fine = match name
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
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
            read("http://100.64.0.7:8080/shop?a=b"),
            both("http://100.64.0.7:8080", "shop")
        );
        assert_eq!(
            read("http://[::1]:80/shop"),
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
            page("https://api.plane.so", "shop"),
            "https://app.plane.so/shop"
        );
    }

    #[test]
    fn leaving_forgets_the_key_and_what_it_opened() {
        let mut setup = Setup {
            step: 4,
            typed: "plane.example.com/shop".into(),
            key: "made-up".into(),
            is_sure: true,
            wants: Some(Wish::Check),
            ..Setup::default()
        };
        setup.leave();
        assert!(setup.key.is_empty() && !setup.is_sure && setup.wants.is_none());
        assert_eq!(
            (setup.step, setup.typed.as_str()),
            (3, "plane.example.com/shop")
        );
    }
}
