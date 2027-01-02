//! A screen that shows the log. The password opens it for one connection, until the screen is
//! left or nobody used it for a while. It opens nothing else.

use std::time::{Duration, Instant};

use murmur_proto::{LOG_OPEN_SECONDS, LogAsk, Request};

const OPEN: Duration = Duration::from_secs(LOG_OPEN_SECONDS);

/// When it was used last, if it is open.
#[derive(Debug, Default)]
pub(crate) struct Opened(Option<Instant>);

impl Opened {
    pub(crate) fn open(&mut self) {
        self.0 = Some(Instant::now());
    }

    pub(crate) fn close(&mut self) {
        self.0 = None;
    }

    /// Whether this request needs no password here.
    pub(crate) fn allows(&mut self, request: &Request) -> bool {
        self.allows_at(request, Instant::now())
    }

    fn allows_at(&mut self, request: &Request, now: Instant) -> bool {
        let Request::Log(LogAsk::Read { follow, .. }) = request else {
            return false;
        };
        let used = self.0.filter(|used| now.duration_since(*used) < OPEN);
        self.0 = match follow {
            true => used,
            false => used.map(|_| now),
        };
        used.is_some()
    }
}

#[cfg(test)]
mod tests {
    use murmur_proto::{LogWanted, RoomAsk};

    use super::*;

    fn read(follow: bool) -> Request {
        Request::Log(LogAsk::Read {
            machines: Vec::new(),
            wanted: LogWanted::default(),
            follow,
        })
    }

    #[test]
    fn it_opens_the_log_and_nothing_else() {
        let mut opened = Opened::default();
        assert!(!opened.allows(&read(false)), "closed at the start");
        opened.open();
        assert!(opened.allows(&read(false)) && opened.allows(&read(true)));
        for other in [
            Request::Log(LogAsk::SetAgents { allowed: true }),
            Request::Room(RoomAsk::Templates),
            Request::Leave,
        ] {
            assert!(!opened.allows(&other), "{other:?}");
        }
        opened.close();
        assert!(!opened.allows(&read(false)));
    }

    #[test]
    fn it_closes_if_nobody_uses_it_and_following_is_no_use() {
        let start = Instant::now();
        let mut opened = Opened(Some(start));
        let half = start + OPEN / 2;
        assert!(opened.allows_at(&read(true), half));
        assert!(!opened.allows_at(&read(true), start + OPEN));

        let mut used = Opened(Some(start));
        assert!(used.allows_at(&read(false), half));
        assert!(used.allows_at(&read(true), start + OPEN), "it was used");
        assert!(!used.allows_at(&read(false), half + OPEN));
        assert!(!used.allows_at(&read(false), half), "it stays closed");
    }
}
