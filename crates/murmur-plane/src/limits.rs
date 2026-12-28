use std::time::Duration;

/// How long to wait and how much to accept. The defaults fit normal use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// For finding the server and connecting to it.
    pub connect: Duration,
    /// For one whole request with its answer.
    pub answer: Duration,
    /// The longest answer, in bytes.
    pub bytes: usize,
    /// How long one call may wait in total because too many requests were made.
    /// After that it ends with [`PlaneError::RateLimit`](crate::PlaneError::RateLimit).
    pub patience: Duration,
    /// The pause before the first new attempt; it doubles with each one.
    pub pause: Duration,
    /// How many requests to make in a minute with one key. Plane allows 60, unless
    /// the owner of the server changed it.
    pub per_minute: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(10),
            answer: Duration::from_secs(60),
            bytes: 16_000_000,
            patience: Duration::from_secs(90),
            pause: Duration::from_secs(1),
            per_minute: 60,
        }
    }
}
