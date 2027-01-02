//! What `murmur web` understands.

use clap::{ArgGroup, Subcommand};

use super::{Switch, Yes};

pub const WEB: &str = "\
Examples:
  murmur web                   Which machine serves the page, and its address
  murmur web phone             Show the address as a picture for a phone
  murmur web move laptop       The page goes to laptop
  murmur web move --auto       murmur picks the machine again
  murmur web never laptop      The page never goes to laptop
  murmur web end pocket        Sign out the device pocket

Each of your machines answers at its own address. One serves the page, and the others
lead there. If it is gone, another one goes on within seconds.";

#[derive(Debug, Subcommand)]
pub enum Web {
    /// Show which machine serves the page, and why a phone cannot open it
    Status,
    /// Turn the web page on
    Enable,
    /// Turn the web page off
    Disable,
    /// Show the address of the page as a picture that a phone reads
    Phone,
    /// Choose the machine that serves the page, or let murmur pick it
    #[command(group(ArgGroup::new("where").required(true).args(["machine", "auto"])))]
    Move {
        machine: Option<String>,
        /// murmur picks: one that stays on, and that your other machines reach
        #[arg(long)]
        auto: bool,
    },
    /// Never serve the page on a machine
    Never {
        machine: String,
        /// It may serve the page again
        #[arg(long)]
        off: bool,
    },
    /// List the devices that are signed in
    Devices,
    /// Say that a new sign-in was you
    Known {
        #[arg(value_name = "DEVICE")]
        device: String,
    },
    /// Sign out a device, or all
    #[command(group(ArgGroup::new("which").required(true).args(["device", "all"])))]
    End {
        #[arg(value_name = "DEVICE")]
        device: Option<String>,
        /// All devices
        #[arg(long)]
        all: bool,
        #[command(flatten)]
        yes: Yes,
    },
    /// Let phones open the page over https. Not ready yet, so no help shows it
    #[command(hide = true)]
    App {
        #[arg(value_enum)]
        state: Switch,
    },
    /// Before 0.9. Only says what to do instead.
    #[command(hide = true)]
    Pair,
    /// Before 0.9. Only says what to type instead.
    #[command(hide = true)]
    Revoke {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        rest: Vec<String>,
    },
}
