//! Everything that connects Claude Code to murmur: the MCP server, the hook
//! handlers, the `/murmur` skill and the plugin that installs them. All of it
//! is a thin client of the daemon.

mod context;
mod error;
mod frame;
mod history;
mod hook;
mod identity;
mod ids;
mod instances;
mod mcp;
mod overview;
mod plugin;
mod skill;
mod text;
mod tools;
mod wait;

pub use context::{Context, Output};
pub use error::AgentError;
pub use hook::{HookEvent, handle_hook, run_hook};
pub use mcp::{serve_mcp, serve_mcp_on};
pub use plugin::{Claude, InstalledClaude, install_plugin, uninstall_plugin, write_plugin};
pub use skill::run_skill;
pub use wait::WAIT_LIMIT;
