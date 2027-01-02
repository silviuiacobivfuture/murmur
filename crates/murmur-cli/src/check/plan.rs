//! How to install Tailscale on each system, in the ways that its makers
//! describe: <https://tailscale.com/docs/install>. Checked in December 2026.

use super::install::{Host, Os, Packages};

const SCRIPT: &str = "https://tailscale.com/install.sh";
const MAC_PACKAGE: &str = "https://pkgs.tailscale.com/stable/Tailscale-latest-macos.pkg";
const WINDOWS_PACKAGE: &str = "https://pkgs.tailscale.com/stable/tailscale-setup-latest-amd64.msi";
/// Tailscale's team at Apple, which signs its packages.
const MAC_SIGNER: &str = "(W5364U7YZB)";

/// A program that downloads files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetcher {
    Curl,
    Wget,
}

/// One program to run, with its arguments. No shell is involved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub program: &'static str,
    pub args: Vec<String>,
    /// Go on only if its output has this.
    pub must_say: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan(pub Vec<Step>);

/// What the choice depends on besides the system.
#[derive(Debug, Clone, Copy)]
pub struct Means<'a> {
    pub fetcher: Option<Fetcher>,
    pub winget: bool,
    pub root: bool,
    /// A new folder, which only this account can write to.
    pub folder: &'a str,
}

impl Step {
    fn new(program: &'static str, args: &[&str]) -> Self {
        Self {
            program,
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            must_say: None,
        }
    }

    fn download(fetcher: Fetcher, url: &str, file: &str) -> Self {
        match fetcher {
            Fetcher::Curl => Self::new("curl", &["-fsSL", "--proto", "=https", "-o", file, url]),
            Fetcher::Wget => Self::new("wget", &["-q", "--https-only", "-O", file, url]),
        }
    }

    pub fn sudo(root: bool, program: &'static str, args: &[&str]) -> Self {
        if root {
            return Self::new(program, args);
        }
        Self::new("sudo", &[&[program], args].concat())
    }

    /// As a person would type it.
    pub fn shown(&self) -> String {
        let mut line = self.program.to_owned();
        for arg in &self.args {
            line += &if arg.contains(' ') {
                format!(" \"{arg}\"")
            } else {
                format!(" {arg}")
            };
        }
        line
    }
}

impl Host {
    /// Starts the service of a client that is there. `None` where a person must do it.
    pub fn start_step(&self, root: bool) -> Option<Step> {
        match self.os {
            Os::Linux(_) => Some(Step::sudo(
                root,
                "systemctl",
                &["enable", "--now", "tailscaled"],
            )),
            Os::Mac { .. } => Some(Step::new("open", &["-a", "Tailscale"])),
            // Windows starts services only for an administrator.
            Os::Windows | Os::Other => None,
        }
    }

    /// `None` if this system needs a person to do it, or no program is there
    /// that can download it.
    pub fn plan(&self, means: Means) -> Option<Plan> {
        let Means {
            fetcher,
            winget,
            root,
            folder,
        } = means;
        let steps = match self.os {
            // Arch builds its own package. Installing without a full update can
            // fail when the list of packages is old, and then says so.
            Os::Linux(Packages::Pacman) => vec![Step::sudo(
                root,
                "pacman",
                &["-S", "--needed", "--noconfirm", "tailscale"],
            )],
            Os::Linux(Packages::Nix) | Os::Other => return None,
            // It adds Tailscale's own packages, since distributions often have
            // old ones. It calls sudo itself.
            Os::Linux(_) => {
                let file = format!("{folder}/install.sh");
                vec![
                    Step::download(fetcher?, SCRIPT, &file),
                    Step::new("sh", &[&file]),
                ]
            }
            // The same package as below. Homebrew also keeps it up to date.
            Os::Mac { brew: true } => vec![
                Step::new("brew", &["install", "--cask", "tailscale-app"]),
                Step::new("open", &["-a", "Tailscale"]),
            ],
            Os::Mac { brew: false } => {
                let file = format!("{folder}/Tailscale.pkg");
                let check = Step {
                    must_say: Some(MAC_SIGNER),
                    ..Step::new("pkgutil", &["--check-signature", &file])
                };
                vec![
                    Step::download(fetcher?, MAC_PACKAGE, &file),
                    check,
                    Step::sudo(root, "installer", &["-pkg", &file, "-target", "/"]),
                    Step::new("open", &["-a", "Tailscale"]),
                ]
            }
            Os::Windows if winget => {
                let args = "install --id Tailscale.Tailscale -e --source winget \
                            --accept-source-agreements --accept-package-agreements";
                let args: Vec<_> = args.split_whitespace().collect();
                vec![Step::new("winget", &args)]
            }
            Os::Windows => {
                let file = format!(r"{folder}\tailscale.msi");
                vec![
                    Step::download(fetcher?, WINDOWS_PACKAGE, &file),
                    Step::new("msiexec", &["/i", &file]),
                ]
            }
        };
        Some(Plan(steps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(host: &Host, fetcher: Option<Fetcher>, winget: bool, root: bool) -> Vec<String> {
        let means = Means {
            fetcher,
            winget,
            root,
            folder: "/t",
        };
        let plan = host.plan(means);
        plan.map_or(Vec::new(), |plan| plan.0.iter().map(Step::shown).collect())
    }

    #[test]
    fn linux_uses_its_package_or_the_official_script() {
        let host = |id: &str| Host::new("linux", "x86_64", id, false);
        let pacman = "pacman -S --needed --noconfirm tailscale";
        let arch = host("ID=arch");
        assert_eq!(lines(&arch, None, false, true), [pacman]);
        assert_eq!(lines(&arch, None, false, false), [format!("sudo {pacman}")]);
        for id in ["ID=ubuntu", "ID=fedora", "ID=opensuse", "ID=void"] {
            assert_eq!(
                lines(&host(id), Some(Fetcher::Curl), false, false),
                [
                    "curl -fsSL --proto =https -o /t/install.sh https://tailscale.com/install.sh",
                    "sh /t/install.sh",
                ]
            );
        }
        let wget = lines(&host("ID=debian"), Some(Fetcher::Wget), false, false);
        assert!(wget[0].starts_with("wget -q --https-only -O /t/install.sh https://"));
        assert!(lines(&host("ID=debian"), None, false, false).is_empty());
        assert!(lines(&host("ID=nixos"), Some(Fetcher::Curl), false, false).is_empty());
    }

    #[test]
    fn a_service_is_started_where_murmur_can_do_that() {
        let shown = |system: &str| {
            let host = Host::new(system, "x86_64", "ID=arch", false);
            host.start_step(false).map(|step| step.shown())
        };
        let linux = "sudo systemctl enable --now tailscaled";
        assert_eq!(shown("linux").as_deref(), Some(linux));
        assert_eq!(shown("macos").as_deref(), Some("open -a Tailscale"));
        assert_eq!(shown("windows"), None);
    }

    #[test]
    fn macos_uses_homebrew_or_the_signed_package() {
        let host = |brew| Host::new("macos", "aarch64", "", brew);
        assert_eq!(
            lines(&host(true), None, false, false),
            ["brew install --cask tailscale-app", "open -a Tailscale"]
        );
        let package = lines(&host(false), Some(Fetcher::Curl), false, false);
        assert_eq!(
            package[1..],
            [
                "pkgutil --check-signature /t/Tailscale.pkg",
                "sudo installer -pkg /t/Tailscale.pkg -target /",
                "open -a Tailscale",
            ]
        );
    }

    #[test]
    fn windows_uses_winget_or_the_installer() {
        let host = Host::new("windows", "x86_64", "", false);
        let winget = lines(&host, None, true, false);
        assert!(winget[0].starts_with("winget install --id Tailscale.Tailscale -e "));
        let msi = lines(&host, Some(Fetcher::Curl), false, false);
        assert_eq!(msi[1], r"msiexec /i /t\tailscale.msi");
    }
}
