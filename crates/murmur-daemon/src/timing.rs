//! How long the daemon waits before it acts by itself. Tests use shorter times.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// Between two looks at the main machine, the lead and where new ones start.
    pub look: Duration,
    /// The main machine is replaced after it was away this long, and a
    /// lead counts as gone.
    pub missing: Duration,
    /// A machine that stood still this long was asleep: others may have replaced
    /// it, and an answer from before counts no more.
    pub asleep: Duration,
    /// This machine must have been on the network this long to judge others.
    pub own_net: Duration,
    /// A main machine that came back asks for the role once it stayed this long.
    pub calm: Duration,
    /// A request to move a role ends unanswered.
    pub role_request: Duration,
    /// After both sides accepted, the new holder has to report in.
    pub report_in: Duration,
    /// A Claude that was started and says nothing is ended.
    pub start_silent: Duration,
    /// After the daemon started, hooks have to come back for their dialogs.
    pub reclaim: Duration,
    /// A permission that nobody allows is denied.
    pub permission: Duration,
    /// A worker that is away this long gives its task back.
    pub give_back: Duration,
    /// After its turn ended, a worker has this long to say how its task stands.
    pub silent: Duration,
    /// Between two times that an agent is woken only for news about tasks.
    pub news: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            look: Duration::from_secs(30),
            missing: Duration::from_secs(120),
            asleep: Duration::from_secs(120),
            own_net: Duration::from_secs(60),
            calm: Duration::from_secs(300),
            role_request: Duration::from_millis(murmur_proto::ROLE_REQUEST_MILLIS),
            report_in: Duration::from_secs(60),
            start_silent: Duration::from_secs(90),
            reclaim: Duration::from_secs(60),
            permission: Duration::from_secs(600),
            give_back: Duration::from_millis(murmur_engine::BACK_MILLIS),
            silent: Duration::from_millis(murmur_engine::SILENT_MILLIS),
            news: Duration::from_secs(120),
        }
    }
}
