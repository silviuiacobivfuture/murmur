//! Exact install commands for the system that murmur runs on.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux(Packages),
    /// With or without Homebrew.
    Mac {
        brew: bool,
    },
    Windows,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Packages {
    Apt,
    Dnf,
    Pacman,
    Zypper,
    Nix,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Tailscale,
    Claude,
    Notifications,
    /// Something that plays a sound file.
    Player,
}

/// The system, as far as install commands and support depend on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub os: Os,
    /// For example "Arch Linux on x86_64".
    pub name: String,
    pub supported: bool,
}

impl Host {
    /// `os` and `arch` as Rust names them; `release` is `/etc/os-release`.
    pub fn new(os: &str, arch: &str, release: &str, brew: bool) -> Self {
        let value = |key: &str| {
            let line = release.lines().find_map(|line| line.strip_prefix(key));
            line.map_or("", |text| text.trim_matches(['"', '\'']))
        };
        let (kind, name) = match os {
            "linux" => {
                let ids = format!("{} {}", value("ID="), value("ID_LIKE="));
                let name = match value("PRETTY_NAME=") {
                    "" => "Linux",
                    name => name,
                };
                (Os::Linux(packages(&ids)), name)
            }
            "macos" => (Os::Mac { brew }, "macOS"),
            "windows" => (Os::Windows, "Windows"),
            other => (Os::Other, other),
        };
        Self {
            os: kind,
            name: format!("{name} on {arch}"),
            supported: kind != Os::Other && matches!(arch, "x86_64" | "aarch64"),
        }
    }

    pub fn install(&self, tool: Tool) -> String {
        match (self.os, tool) {
            (Os::Linux(packages), Tool::Tailscale) => match packages {
                Packages::Pacman => {
                    "sudo pacman -S tailscale && sudo systemctl enable --now tailscaled"
                }
                Packages::Nix => "set services.tailscale.enable = true in your configuration",
                // The official script; distributions often have old versions.
                _ => "curl -fsSL https://tailscale.com/install.sh | sh",
            },
            (Os::Mac { brew: true }, Tool::Tailscale) => "brew install --cask tailscale-app",
            (Os::Mac { .. }, Tool::Tailscale) => {
                "install the app from https://tailscale.com/download/mac"
            }
            (Os::Windows, Tool::Tailscale) => "winget install --id Tailscale.Tailscale -e",
            (Os::Other, Tool::Tailscale) => "install it from https://tailscale.com/download",
            (Os::Mac { brew: true }, Tool::Claude) => "brew install --cask claude-code",
            (Os::Windows, Tool::Claude) => "winget install --id Anthropic.ClaudeCode -e",
            (_, Tool::Claude) => "curl -fsSL https://claude.ai/install.sh | bash",
            (Os::Linux(packages), Tool::Notifications) => match packages {
                Packages::Apt => "sudo apt install dunst",
                Packages::Dnf => "sudo dnf install dunst",
                Packages::Pacman => "sudo pacman -S dunst",
                Packages::Zypper => "sudo zypper install dunst",
                Packages::Nix => "set services.dunst.enable = true in Home Manager",
                Packages::Unknown => "install dunst with your package manager",
            },
            (_, Tool::Notifications) => "not available on this system",
            (Os::Linux(packages), Tool::Player) => match packages {
                Packages::Apt => "sudo apt install pipewire-bin",
                Packages::Dnf => "sudo dnf install pipewire-utils",
                Packages::Pacman => "sudo pacman -S pipewire",
                Packages::Zypper => "sudo zypper install pipewire-tools",
                Packages::Nix => "set services.pipewire.enable = true in your configuration",
                Packages::Unknown => "install pipewire or alsa-utils with your package manager",
            },
            (_, Tool::Player) => "repair the system, which has a player of its own",
        }
        .into()
    }

    pub fn start_tailscale(&self) -> &'static str {
        match self.os {
            Os::Linux(_) => "sudo systemctl enable --now tailscaled",
            Os::Windows => "Start-Service Tailscale (in an administrator PowerShell)",
            Os::Mac { .. } | Os::Other => "open the Tailscale app",
        }
    }

    pub fn connect_tailscale(&self) -> &'static str {
        match self.os {
            Os::Linux(_) => "sudo tailscale login (for Headscale, add --login-server=<server URL>)",
            _ => "tailscale login (for Headscale, add --login-server=<server URL>)",
        }
    }

    pub fn turn_on_tailscale(&self) -> &'static str {
        match self.os {
            Os::Linux(_) => "sudo tailscale up",
            _ => "tailscale up",
        }
    }

    /// Whether murmur has a `Plan` for this system.
    pub fn can_install_tailscale(&self) -> bool {
        !matches!(self.os, Os::Linux(Packages::Nix) | Os::Other)
    }

    /// For one server, or for that of Tailscale itself.
    pub fn sign_in(&self, server: Option<&str>) -> String {
        let sudo = match self.os {
            Os::Linux(_) => "sudo ",
            _ => "",
        };
        let server = server.map(|url| format!(" --login-server={url}"));
        format!("{sudo}tailscale login{}", server.unwrap_or_default())
    }

    pub fn allow_incoming(&self) -> &'static str {
        match self.os {
            Os::Linux(_) => "sudo tailscale set --shields-up=false",
            _ => "tailscale set --shields-up=false",
        }
    }

    /// Shows which program uses a UDP port.
    pub fn find_port_user(&self, port: u16) -> String {
        match self.os {
            Os::Linux(_) => format!("sudo ss -lunp 'sport = :{port}'"),
            Os::Windows => {
                format!("Get-Process -Id (Get-NetUDPEndpoint -LocalPort {port}).OwningProcess")
            }
            _ => format!("sudo lsof -nP -iUDP:{port}"),
        }
    }
}

/// `ids` holds the distribution's own ID and those it is based on.
fn packages(ids: &str) -> Packages {
    ids.split_whitespace()
        .find_map(|id| {
            Some(match id {
                "debian" | "ubuntu" => Packages::Apt,
                "fedora" | "rhel" | "centos" => Packages::Dnf,
                "arch" => Packages::Pacman,
                "suse" | "opensuse" => Packages::Zypper,
                "nixos" => Packages::Nix,
                _ => return None,
            })
        })
        .unwrap_or(Packages::Unknown)
}
