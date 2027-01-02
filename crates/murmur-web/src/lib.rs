//! Murmur's web page and the small HTTP server behind it. The page looks and
//! works like the window (`murmur-window`), and has the same parts.
//!
//! The daemon keeps one [`Phones`] for as long as it runs, and a [`Server`]
//! while the page is turned on. The server is an ordinary client of the daemon:
//! it forwards a fixed list of requests and can do nothing else.
//!
//! - `phones`, `signin`: which devices are signed in, and how one gets in.
//! - `gate`: checks made before any request is answered.
//! - `https`: https on the port of http, with a certificate from the daemon.
//! - `signature`: requests that a phone signed with a key of its own.
//! - `routes`, `api`, `history`, `owner`, `live`: the requests themselves.
//! - `signpost`: what a machine shows while another one serves the page.
//! - `pictures`: small copies of pictures.
//! - `download`, `upload`: files, through private folders that are cleaned up.
//! - `files`, `view`, `media`: what the viewer shows of a file, and plays.
//! - `squeeze`: compression, and what a browser may keep.
//! - `visits`: which devices got here, for those that cannot connect.
//! - `hub`, `hubs`: one subscription to each room, shared by all open pages.
//! - `passes`: how a phone gets from the page of one machine to another.
//! - `people`, `persons`: other Humans in a room, and chats with them.
//! - `roles`: roles, dialogs, the inbox, and what agents did.
//! - `log`: the screen of the log, and for which open page the password was given.
//! - `ways`: a text for the clipboard, and what an error means.
//! - `unlocked`: for which phone and room the PIN was given.

mod agents;
mod api;
mod asks;
mod assets;
mod backup;
mod chat;
mod codes;
mod context;
mod daemon;
mod device;
mod disk;
mod download;
mod drive;
mod early;
mod error;
mod extra;
mod files;
mod flow;
mod gate;
mod herdr;
mod history;
mod https;
mod hub;
mod hubs;
mod inbox;
mod inside;
mod limits;
mod live;
mod log;
mod machines;
mod map;
mod media;
mod messages;
mod more;
mod nets;
mod own;
mod owner;
mod parts;
mod passes;
mod people;
mod persons;
mod phones;
mod pictures;
mod plane;
mod respond;
mod roles;
mod rooms;
mod routes;
mod seek;
mod server;
mod settings;
mod share;
mod sheets;
mod short;
mod signature;
mod signin;
mod signpost;
mod sounds;
mod squeeze;
mod unlocked;
mod upload;
mod view;
mod viewer;
mod visits;
mod ways;
mod work;
mod work_limits;

pub use device::{Given, Phone, PhoneStore};
pub use error::WebError;
pub use https::Https;
pub use passes::{Book, Found, Ticket, hash_of, mark_of, new_code, seal_of};
pub use phones::Phones;
pub use server::{Config, Server};
pub use signature::PhoneKey;
pub use signpost::Signpost;
pub use unlocked::CLOSED;
