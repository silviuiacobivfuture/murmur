//! Tailscale and its networks.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "tailnet.denied",
        "On Linux, Tailscale lets only root and one chosen account, its operator, list, add or switch networks. The operator is a setting of each network, so a new one starts without it.",
        &[
            "Programs that run as you can control Tailscale after this. Run `sudo tailscale set --operator=$USER` once for this network.",
            "Otherwise run the command with sudo yourself.",
        ],
    ),
    entry(
        "tailnet.not_connected",
        "Tailscale is installed but not logged in or turned off. murmur reaches your other machines only through it.",
        &[
            "Run `tailscale login`. For Headscale, add --login-server=<your server URL>.",
            "If it is only turned off, run `tailscale up`. On Linux, type `sudo` before both.",
        ],
    ),
    entry(
        "tailnet.not_installed",
        "murmur connects your machines over Tailscale or Headscale, and the `tailscale` command was not found.",
        &[
            "Run `murmur doctor`. It shows the command that installs Tailscale on this machine.",
            "Sign in with the same account as on your other machines. Then run `murmur setup`.",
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
            "Run `tailscale login` to add one that is missing.",
        ],
    ),
    entry(
        "tailnet.timed_out",
        "The Tailscale service did not answer in time.",
        &["Restart the Tailscale service. Then try again."],
    ),
    entry(
        "tailnet.too_old",
        "The installed Tailscale client does not know a command that murmur needs, for example to list its networks. Version 1.96 and newer have it.",
        &["Update Tailscale. Then try again."],
    ),
    entry(
        "tailnet.unreadable",
        "Tailscale's status has a form this version of murmur does not know.",
        &["Update both Tailscale and murmur."],
    ),
];
