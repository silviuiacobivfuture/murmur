//! Murmur's mobile page and the small HTTP server behind it.
//!
//! The daemon keeps one [`Phones`] for as long as it runs, and a [`Server`]
//! while the page is turned on. The server is an ordinary client of the daemon:
//! it forwards a fixed list of requests and can do nothing else.
//!
//! - `phones`, `codes`: which phones are paired, and how one becomes paired.
//! - `gate`: checks made before any request is answered.
//! - `routes`, `api`, `live`, `download`: the requests themselves.
//! - `hub`: one subscription to the daemon, shared by all open pages.

mod api;
mod assets;
mod codes;
mod daemon;
mod download;
mod error;
mod gate;
mod hub;
mod limits;
mod live;
mod phones;
mod respond;
mod routes;
mod server;

pub use error::WebError;
pub use phones::{Phone, PhoneStore, Phones};
pub use server::{Config, PairCode, Server};
