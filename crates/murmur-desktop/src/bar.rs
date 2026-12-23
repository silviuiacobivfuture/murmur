//! One line about murmur for a status bar.
//!
//! i3blocks, with `format=json`:
//!
//! ```text
//! [murmur]
//! command=murmur bar --json
//! format=json
//! interval=5
//! ```
//!
//! py3status, whose `external_script` takes a program without arguments and
//! reads the text and then a colour, needs a script that runs `murmur bar`:
//!
//! ```text
//! external_script murmur {
//!     script_path = "/path/to/that/script"
//!     cache_timeout = 5
//! }
//! ```

use std::path::Path;

use murmur_proto::{Direction, Status, Transfer};
use serde::Serialize;

use crate::notify::Pending;

const ATTENTION: &str = "#e9be6e";
const PROBLEM: &str = "#f0869a";

/// The line. As JSON it has the field names of the i3bar protocol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Bar {
    pub full_text: String,
    /// For when the bar is short of space.
    pub short_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<&'static str>,
}

impl Bar {
    /// `status` is `None` if the daemon does not answer. `folder` is the one
    /// given to the notifier, which learns from this call that a bar exists.
    pub fn new(status: Option<&Status>, folder: &Path) -> Self {
        let pending = Pending::new(folder);
        // The line is still useful if the folder cannot be written.
        let _ = pending.bar_is_alive();
        Self::compose(status, pending.bar_notice())
    }

    fn compose(status: Option<&Status>, notice: Option<String>) -> Self {
        let Some(status) = status else {
            return Self::plain("murmur stopped", "stopped", Some(PROBLEM));
        };
        if status.session.is_none() {
            return Self::plain("murmur not set up", "not set up", None);
        }
        let others = || status.machines.iter().filter(|machine| !machine.is_this);
        let online = others().filter(|machine| machine.online).count();
        let mut parts = vec![format!("{online}/{} online", others().count())];
        let mut short = format!("{online}/{}", others().count());
        let mut color = None;
        parts.extend(moving(&status.transfers));
        if let Some(notice) = notice {
            parts.push(notice);
        }
        let waiting = status.approvals.len();
        if waiting > 0 {
            parts.insert(0, format!("{waiting} to approve"));
            short = format!("{waiting} to approve");
            color = Some(ATTENTION);
        }
        Self::plain(&format!("murmur {}", parts.join(" · ")), &short, color)
    }

    fn plain(full: &str, short: &str, color: Option<&'static str>) -> Self {
        Self {
            full_text: full.into(),
            short_text: short.into(),
            color,
        }
    }

    /// For `format=json` in i3blocks and anything that speaks the i3bar protocol.
    pub fn json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The text, then the colour on a second line, for py3status.
    pub fn text(&self) -> String {
        match self.color {
            Some(color) => format!("{}\n{color}", self.full_text),
            None => self.full_text.clone(),
        }
    }
}

fn moving(transfers: &[Transfer]) -> Option<String> {
    let active: Vec<_> = transfers
        .iter()
        .filter(|transfer| !transfer.failed && transfer.done < transfer.total)
        .collect();
    let first = active.first()?;
    let total: u128 = active.iter().map(|t| u128::from(t.total)).sum();
    let done: u128 = active.iter().map(|t| u128::from(t.done)).sum();
    let percent = (done * 100).checked_div(total)?;
    let sending = |t: &&Transfer| t.direction == Direction::Sending;
    let arrow = match (active.iter().any(sending), active.iter().all(sending)) {
        (_, true) => "↑",
        (false, _) => "↓",
        _ => "↕",
    };
    let same = active.iter().all(|t| t.machine == first.machine);
    let place = if same {
        first.machine.to_string()
    } else {
        format!("{} items", active.len())
    };
    Some(format!("{arrow} {place} {percent}%"))
}
