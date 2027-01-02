//! How long the daemon waits before it acts by itself. Tests use shorter times.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// Between two looks at who serves the page, and at the lead.
    pub look: Duration,
    /// A machine or a lead counts as gone after this long.
    pub missing: Duration,
    /// Another machine serves the page once nobody did for this long.
    pub page_gone: Duration,
    /// A machine that the Human picked for the page takes it back after it was there
    /// this long.
    pub page_steady: Duration,
    /// Another lead follows one that cannot lead for this long. Longer than `missing`, so a
    /// laptop that naps keeps it.
    pub lead_takes: Duration,
    /// After a machine said that it starts a lead, others can say that they did so first.
    pub lead_settles: Duration,
    /// The first wait before murmur starts one lead after another. Each next one is longer.
    pub lead_again: Duration,
    /// A lead that works and shows nothing new for this long is stuck.
    pub lead_stuck: Duration,
    /// A machine that stood still this long was asleep: others may have replaced
    /// it, and an answer from before counts no more.
    pub asleep: Duration,
    /// This machine must have been on the network this long to judge others.
    pub own_net: Duration,
    /// A Claude that was started and says nothing is ended.
    pub start_silent: Duration,
    /// As `start_silent`, for one in a window, where the Human may have to answer.
    pub window_silent: Duration,
    /// From the window until murmur's program runs in it.
    pub window_opens: Duration,
    /// After the daemon started, hooks have to come back for their dialogs.
    pub reclaim: Duration,
    /// A permission that nobody allows is denied.
    pub permission: Duration,
    /// A worker that is away this long gives its task back.
    pub give_back: Duration,
    /// After its turn ended, a worker has this long to say how its task stands.
    pub silent: Duration,
    /// Between two times that an agent is woken only for news about tasks.
    pub task_news: Duration,
    /// Between two looks for a new version of murmur.
    pub news: Duration,
    /// How long the page may be away before its terminals end.
    pub terminal_away: Duration,
    /// A PIN counts in a terminal or window for this long without use.
    pub pin_kept: Duration,
    /// A new password by somebody who forgot the old one waits this long.
    pub forgotten: Duration,
    /// Between two automatic backups.
    pub backup: Duration,
    pub plane: PlaneTiming,
}

/// How often Plane is asked, and when its silence is worth telling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaneTiming {
    /// Between two looks at a project.
    pub poll: Duration,
    /// The same after no agent worked for `quiet`.
    pub idle: Duration,
    pub quiet: Duration,
    /// Everything is read anew, since Plane does not tell all changes otherwise.
    pub full: Duration,
    /// The first pause after Plane did not answer. It doubles up to `longest_retry`.
    pub retry: Duration,
    pub longest_retry: Duration,
    /// Screens say so after Plane was silent this long, and then a notification.
    pub silent: Duration,
    pub alarm: Duration,
    /// For one answer.
    pub answer: Duration,
    /// Requests of all machines together. Plane allows 60 with one key.
    pub per_minute: usize,
    /// Between two questions about the order of tasks, which takes one for each.
    pub order: Duration,
    /// Between two changes of the comment that says who did what to a task. Between two of
    /// these comments it is a sixth of that.
    pub story: Duration,
    /// Another machine reads once the one that did was away this long.
    pub lease: Duration,
}

impl PlaneTiming {
    pub const USUAL: Self = Self {
        poll: Duration::from_secs(30),
        idle: Duration::from_secs(120),
        quiet: Duration::from_secs(30 * 60),
        full: Duration::from_secs(60 * 60),
        retry: Duration::from_secs(30),
        longest_retry: Duration::from_secs(300),
        silent: Duration::from_secs(15 * 60),
        alarm: Duration::from_secs(24 * 60 * 60),
        answer: Duration::from_secs(30),
        per_minute: 56,
        order: Duration::from_secs(6),
        story: Duration::from_secs(60),
        lease: Duration::from_secs(15),
    };
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            look: Duration::from_secs(30),
            missing: Duration::from_secs(120),
            page_gone: Duration::from_secs(10),
            page_steady: Duration::from_secs(60),
            lead_takes: Duration::from_secs(180),
            lead_settles: Duration::from_secs(10),
            lead_again: Duration::from_secs(120),
            lead_stuck: Duration::from_secs(60 * 60),
            asleep: Duration::from_secs(120),
            own_net: Duration::from_secs(60),
            start_silent: Duration::from_secs(90),
            window_silent: Duration::from_secs(600),
            window_opens: Duration::from_secs(30),
            reclaim: Duration::from_secs(60),
            permission: Duration::from_secs(600),
            give_back: Duration::from_millis(murmur_engine::BACK_MILLIS),
            silent: Duration::from_millis(murmur_engine::SILENT_MILLIS),
            task_news: Duration::from_secs(120),
            news: Duration::from_millis(murmur_proto::UPDATE_CHECK_MILLIS),
            terminal_away: Duration::from_secs(60),
            pin_kept: Duration::from_secs(600),
            backup: Duration::from_secs(24 * 60 * 60),
            forgotten: Duration::from_millis(murmur_proto::FORGOTTEN_MILLIS),
            plane: PlaneTiming::USUAL,
        }
    }
}
