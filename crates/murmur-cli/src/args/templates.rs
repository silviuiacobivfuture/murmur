//! Texts for new teams.

use std::path::PathBuf;

use clap::Subcommand;

use super::Yes;

#[derive(Debug, Subcommand)]
pub enum Templates {
    /// Show the templates, yours and those that come with murmur
    List,
    /// Show everything that is in one
    Show { name: String },
    /// Keep the texts and roles of a team as a template
    Save {
        team: String,
        name: String,
        /// What such a team is good for, in a few words
        #[arg(long)]
        about: Option<String>,
        /// Instead of your template with this name
        #[arg(long)]
        replace: bool,
    },
    /// Write one to a file, to share it. Without FILE it is printed
    Export { name: String, file: Option<PathBuf> },
    /// Show what is in a file, and keep it as a template
    Import {
        file: PathBuf,
        /// Instead of your template with this name
        #[arg(long)]
        replace: bool,
        #[command(flatten)]
        yes: Yes,
    },
    /// Delete one of yours. Teams that used it stay as they are
    Delete { name: String },
}
