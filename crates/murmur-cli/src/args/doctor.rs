//! Options of `murmur doctor`.

use clap::Args;

use super::On;

#[derive(Debug, Args)]
pub struct Doctor {
    /// Offer to fix what can be fixed, asking before each change
    #[arg(long)]
    pub fix: bool,
    /// With --fix, make every change without asking
    #[arg(long, short, requires = "fix")]
    pub yes: bool,
    #[command(flatten)]
    pub on: On,
}
