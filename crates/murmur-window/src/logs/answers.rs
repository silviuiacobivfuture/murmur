//! What the daemon answered to the screen of the log.

use murmur_proto::{Failure, Reply};

use super::{Asked, list::News};
use crate::{app::App, control::NEEDS_LOGIN};

impl App {
    /// Returns the answer if it belongs to somebody else.
    pub(crate) fn logs_answered(
        &mut self,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        let Some(asked) = self.logs.asked.remove(&id) else {
            return Some(result);
        };
        let logs = &mut self.logs;
        if let (Asked::Page(_) | Asked::Follow, Err(failure)) = (&asked, &result)
            && failure.code == NEEDS_LOGIN[1]
        {
            logs.shut();
            return None;
        }
        match (asked, result) {
            (Asked::Open, Ok(_)) => {
                (logs.is_open, logs.is_over) = (true, false);
                self.read_log();
            }
            (Asked::Open, Err(failure)) => {
                (logs.failure, logs.is_over, logs.focus) = (Some(failure), false, true);
            }
            (Asked::Page(until), Ok(Reply::Log { machines })) => {
                let all = machines.iter().map(|one| one.machine.clone());
                logs.names.extend(all);
                let list = logs.list_mut();
                list.busy = None;
                list.take(machines, until);
            }
            (Asked::Page(_), Err(failure)) => {
                let list = logs.list_mut();
                (list.busy, list.failure) = (None, Some(failure));
            }
            (Asked::Follow, Ok(Reply::Log { machines })) => {
                let is_reading = logs.is_scrolled || logs.list.chosen.is_some();
                if logs.list.follow(machines, is_reading) == News::Again {
                    self.read_log();
                }
            }
            (Asked::Look, Ok(Reply::LogLook(look))) => {
                (logs.look, logs.look_failure) = (Some(look), None);
            }
            (Asked::Look, Err(failure)) => logs.look_failure = Some(failure),
            // The line at the top says it if the window is offline.
            _ => {}
        }
        None
    }
}
