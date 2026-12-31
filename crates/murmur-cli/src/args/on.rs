//! Another machine of the Human that a command is for.

use clap::Args;

#[derive(Debug, Clone, Default, Args)]
pub struct On {
    /// Do it on this machine of yours instead of here
    #[arg(long = "on", id = "on_machine", global = true, value_name = "MACHINE")]
    pub on: Option<String>,
}
