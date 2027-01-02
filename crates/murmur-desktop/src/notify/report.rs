//! Which channels work, for `murmur doctor`.

use murmur_core::Popups;

use super::{Channel, ChannelReport, CursorMode, Missed, Notifier};

impl Notifier {
    /// Checks every channel, for `murmur doctor`. Shows nothing.
    pub fn report(&mut self) -> Vec<ChannelReport> {
        self.pause_checked = None;
        let paused = self.is_paused().then(|| {
            Missed::new(
                "notifications are paused",
                "resume them, for example with `dunstctl set-paused false`",
            )
        });
        let badge = if self.cursor == CursorMode::Off {
            Err(Missed::new(
                "it is turned off",
                "run `murmur config set cursor all`",
            ))
        } else {
            paused.clone().map_or_else(|| self.badge.check(), Err)
        };
        let system = match self.popups {
            Popups::Off => Err(Missed::new(
                "you turned notifications off",
                "run `murmur config set notifications simple`",
            )),
            _ => self.system.check().map_err(|error| Missed::from(&error)),
        };
        let card = match self.popups {
            Popups::Off => system.clone(),
            _ => self.cards.check(),
        };
        let bar = if self.pending.has_bar() {
            Ok(())
        } else {
            Err(Missed::new(
                "no status bar has asked murmur for its line",
                "add `murmur bar` to i3blocks or py3status; this is optional",
            ))
        };
        let results = [
            (Channel::CursorBadge, badge),
            (Channel::Card, paused.clone().map_or(card, Err)),
            (Channel::SystemNotification, paused.map_or(system, Err)),
            (Channel::StatusBar, bar),
            (Channel::NextCommand, Ok(())),
        ];
        let active = results
            .iter()
            .find(|(_, result)| result.is_ok())
            .map(|(channel, _)| *channel);
        results
            .into_iter()
            .map(|(channel, result)| {
                let works = result.is_ok();
                let missed = result.err().unwrap_or_else(|| Missed::new("", ""));
                ChannelReport {
                    channel,
                    works,
                    active: active == Some(channel),
                    why: missed.why,
                    fix: missed.fix,
                }
            })
            .collect()
    }
}
