//! Everything that connects Claude Code to murmur: the MCP server, the hook
//! handlers, the `/murmur` skill and the plugin that installs them. All of it
//! is a thin client of the daemon.

mod arguments;
mod clock;
mod context;
mod drive;
mod error;
mod form;
mod frame;
mod handover;
mod history;
mod hook;
mod how;
mod identity;
mod ids;
mod instances;
mod lead_tools;
mod locate;
mod log_tools;
mod mcp;
mod overview;
mod permission;
mod plugin;
mod question;
mod room_text;
mod room_tools;
mod router_tools;
mod run_tools;
mod seen;
mod shown;
mod skill;
mod subagent;
mod task_hook;
mod task_tools;
mod template_tools;
mod text;
mod title;
mod told;
mod tools;
mod transcript;
mod typed;
mod wait;
mod woken;

pub use context::{Answer, Context, LAUNCHER, Output};
pub use drive::listen as listen_for_orders;
pub use error::AgentError;
pub use form::{Fault, check_draft, check_note, example};
pub use hook::{HookEvent, answer_hook, handle_hook, run_hook};
pub use how::Texts;
pub use locate::{
    find_claude, find_thoroughly, is_plugin_installed, recent_folders, trusted_folders,
};
pub use mcp::{For, serve_mcp, serve_mcp_on};
pub use plugin::{Claude, InstalledClaude, install_plugin, uninstall_plugin, write_plugin};
pub use skill::{is_about_instance, run_skill};
pub use typed::take_typed;
pub use wait::WAIT_LIMIT;
// For what the program itself shows in Claude Code.
pub use murmur_core::quote::disarm;
