//! Whole daemons, talking to each other. One program, so that the tests can
//! run at the same time.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../common/mod.rs"]
mod common;

#[cfg(unix)]
mod always_lead;
mod around;
mod backup;
mod backup_attacks;
mod backup_lost;
mod backup_random;
mod changes;
mod changes_attacks;
mod changes_move;
#[cfg(unix)]
mod claudes;
mod clipboard;
mod collect;
mod commands;
mod contexts;
#[cfg(unix)]
mod contexts_help;
mod contexts_humans;
#[cfg(unix)]
mod contexts_page;
mod contract;
#[cfg(unix)]
mod control;
#[cfg(unix)]
mod control_agents;
#[cfg(unix)]
mod control_attacks;
#[cfg(unix)]
mod control_net;
#[cfg(unix)]
mod control_permit;
#[cfg(unix)]
mod control_rooms;
#[cfg(unix)]
mod control_stream;
mod cut_off;
mod daemons;
mod defaults;
mod dialogs;
mod drive;
mod drive_attacks;
mod drive_fresh;
#[cfg(unix)]
mod drive_memory;
#[cfg(unix)]
mod drive_servers;
#[cfg(unix)]
mod drive_servers_afar;
#[cfg(unix)]
mod drive_servers_inside;
mod files;
mod files_shared;
#[cfg(unix)]
mod first_pin;
mod fleet;
mod humans;
mod inbox;
mod levels_login;
mod log;
mod log_agents;
mod log_screen;
mod login;
mod login_attacks;
#[cfg(unix)]
mod login_stolen;
mod login_typed;
mod machine;
#[cfg(unix)]
mod net_list;
#[cfg(unix)]
mod net_move;
mod news;
// Its stand-in for Tailscale is a shell script.
mod lend;
mod limits;
#[cfg(unix)]
mod nets;
mod old_clients;
mod old_data;
#[cfg(unix)]
mod own;
#[cfg(unix)]
mod own_forgotten;
mod own_messages;
mod page_moves;
mod page_room;
mod page_sign_in;
mod page_sign_in_attacks;
mod page_update;
mod people;
mod phones;
mod projects;
#[cfg(unix)]
mod proofs;
// Its stand-in for Tailscale is a shell script.
#[cfg(unix)]
mod reach;
mod removal;
mod rooms;
#[cfg(unix)]
mod route;
#[cfg(unix)]
mod router;
#[cfg(unix)]
mod router_attacks;
mod secrets;
mod setup;
// Its stand-in for Claude Code is a shell script.
mod groups;
mod guide;
#[cfg(unix)]
mod lead_removed;
#[cfg(unix)]
mod share;
mod sounds;
#[cfg(unix)]
mod ssh;
#[cfg(unix)]
mod ssh_commands;
#[cfg(unix)]
mod start;
#[cfg(unix)]
mod start_agent;
#[cfg(unix)]
mod start_allowed;
#[cfg(unix)]
mod start_asleep;
#[cfg(unix)]
mod start_context;
#[cfg(unix)]
mod start_places;
#[cfg(unix)]
mod start_summary;
#[cfg(unix)]
mod start_windows;
#[cfg(unix)]
mod start_wishes;
mod steering;
#[cfg(unix)]
mod stolen;
mod storage;
mod subagents;
mod swapped;
mod templates;
#[cfg(unix)]
mod terminal;
mod trust;
mod trust_attacks;
#[cfg(unix)]
mod typed;
mod unread;
mod versions;
mod versions_mend;
#[cfg(unix)]
mod ways_out;
mod work;
mod work_access;
#[cfg(unix)]
mod yes;
