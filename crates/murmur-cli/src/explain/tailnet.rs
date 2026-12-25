//! Tailscale and its networks.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "tailnet.denied",
        "On Linux, Tailscale lets only root and one chosen account, its operator, list, add or switch networks. The operator is a setting of each network, so a new one starts without it.",
        &[
            "Run `sudo tailscale set --operator=$USER` once for this network. Programs that run as you can then control Tailscale too.",
            "Otherwise run the command with sudo yourself.",
        ],
    ),
    entry(
        "tailnet.login_cancelled",
        "The login was stopped before the network accepted this machine. If Tailscale was connected to another network before, murmur has switched back to it.",
        &["Run `murmur setup` to try again."],
    ),
    entry(
        "tailnet.login_failed",
        "The Tailscale client or the network's server refused the login. The reason is in the message.",
        &[
            "Check the address of the server, then run `murmur setup` again.",
            "On a private network, ask the server's administrator whether this machine may join.",
        ],
    ),
    entry(
        "tailnet.login_timed_out",
        "The login needs a person who opens the address and signs in. On a private network an administrator may also have to approve the machine. That did not happen in time.",
        &["Run `murmur setup` again. It shows a new address."],
    ),
    entry(
        "tailnet.not_connected",
        "Tailscale is installed but not logged in or turned off. murmur reaches your other machines only through it.",
        &[
            "Run `murmur setup`, which asks for the network and logs in.",
            "Or do it yourself: `tailscale login`, and for Headscale add --login-server=<your server URL>.",
        ],
    ),
    entry(
        "tailnet.not_installed",
        "murmur connects your machines over Tailscale or Headscale, and the `tailscale` command was not found.",
        &[
            "Run `murmur setup` in a terminal. It offers to install Tailscale and to log in.",
            "Or run `murmur doctor` for the install command, and log in with the same account as on your other machines.",
        ],
    ),
    entry(
        "tailnet.service_down",
        "The `tailscale` command works, but its background service does not answer.",
        &[
            "On Linux, run `sudo systemctl enable --now tailscaled`. Elsewhere, open the Tailscale app.",
        ],
    ),
    entry(
        "tailnet.setting_failed",
        "Tailscale did not accept a change of its settings. On Linux it accepts them only from root or its chosen operator.",
        &["Run `sudo tailscale set --shields-up=false` yourself."],
    ),
    entry(
        "tailnet.shields_unknown",
        "murmur could not find out whether Tailscale blocks incoming connections.",
        &["If other machines cannot reach this one, run `tailscale set --shields-up=false`."],
    ),
    entry(
        "tailnet.shields_up",
        "Tailscale's \"shields up\" setting blocks all incoming connections, so other machines cannot reach murmur here.",
        &["Run `tailscale set --shields-up=false`, or `murmur doctor --fix`."],
    ),
    entry(
        "tailnet.switch_failed",
        "The Tailscale client did not change to the other network. It says why.",
        &[
            "Run `tailscale switch --list` to see the networks it knows.",
            "Run `murmur setup` to log in to one that is missing.",
        ],
    ),
    entry(
        "tailnet.timed_out",
        "The Tailscale service did not answer in time.",
        &["Restart the Tailscale service, then try again."],
    ),
    entry(
        "tailnet.too_old",
        "The installed Tailscale client does not know a command that murmur needs, for example to list its networks. Version 1.96 and newer have it.",
        &["Update Tailscale, then try again."],
    ),
    entry(
        "tailnet.unreadable",
        "Tailscale's status has a form this version of murmur does not know.",
        &["Update both Tailscale and murmur."],
    ),
];
