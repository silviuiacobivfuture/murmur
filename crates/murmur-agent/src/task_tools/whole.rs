//! One task with all of its text.

use murmur_proto::{Check, Task};

use crate::{frame, identity::Identity, text};

pub(super) fn whole(task: &Task, me: &Identity) -> String {
    let now = text::now();
    let mut out = format!("It is {}.\n", text::utc(now));
    let rules = me.status.settings.rules_at(&task.info);
    let checks = Check::ALL.into_iter().filter(|check| rules.has(*check));
    let checks: Vec<_> = checks.map(Check::word).collect();
    if !checks.is_empty() {
        out += &format!("What counts here: {}.\n", checks.join("; "));
    }
    if let Some(way) = rules.way_for_agents() {
        out += &format!("{way}\n");
    }
    out + &frame::task(task, Some(&me.address), frame::TOOL_BUDGET / 2, now)
}
