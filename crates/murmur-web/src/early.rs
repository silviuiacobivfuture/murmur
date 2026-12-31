//! What a browser gets before the page itself: a script that says why the page did
//! not start. It is no part of the page's own script, since a fault there stops all
//! of it.

pub(crate) const FIRST: &str = include_str!("../page/first.js");
