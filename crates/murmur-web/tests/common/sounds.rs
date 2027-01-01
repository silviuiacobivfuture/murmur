//! Which sounds the Human hears, as a daemon answers about them. Also used by the tests
//! of the window, so that both show the same.

use murmur_proto::{
    Reply, Silence, SoundAsk, SoundMachine, SoundPlace, SoundReply, SoundSettings, SoundState,
    SoundWhy, Status,
};

use super::{MINUTE, failure, now};

#[derive(Default)]
pub struct Sounds {
    pub settings: SoundSettings,
    /// The name of the chosen machine.
    chosen: Option<murmur_core::Label>,
    /// As set by the Human, by the place in the list of machines.
    volumes: Vec<(usize, u8)>,
    /// All of them are silent.
    pub deaf: bool,
    /// The Human looks at the page.
    pub page: bool,
}

impl Sounds {
    /// The first machine plays, the second one is muted, and the third did not answer.
    fn state(&self, status: &Status) -> SoundState {
        let own = status.machines.iter().filter(|one| !one.is_foreign);
        let machines: Vec<_> = own
            .enumerate()
            .map(|(place, one)| {
                let set = self.volumes.iter().rfind(|(at, _)| *at == place);
                let muted = (place == 1 || self.deaf).then(|| {
                    let fix = "turn its sound on";
                    failure("sound.muted", "The speakers are muted", "", fix)
                });
                SoundMachine {
                    name: one.name.clone(),
                    is_this: one.is_this,
                    online: one.online,
                    volume: (one.online && place != 2)
                        .then_some(set.map_or(60, |(_, volume)| *volume)),
                    used: (place != 0).then_some(12 * MINUTE),
                    problem: muted.filter(|_| one.online),
                    player: "pw-play".into(),
                }
            })
            .collect();
        let noon = 12 * 60;
        let silence = match self.settings.quiet {
            // It is always night here, so that a picture of it stays the same.
            Some(_) if self.settings.on && self.settings.paused_until < now() => {
                Some(Silence::QuietHours)
            }
            _ => self.settings.silence(now(), noon),
        };
        let can = |one: &&SoundMachine| one.problem.is_none() && one.volume.unwrap_or(0) > 0;
        let first = machines.iter().find(can);
        let plays = first.map(|one| SoundPlace {
            machine: one.name.clone(),
            page: self.page.then(|| "my-phone".into()),
            why: match self.chosen {
                Some(_) => SoundWhy::Chosen,
                None => SoundWhy::Used,
            },
        });
        SoundState {
            settings: self.settings.clone(),
            chosen: self.chosen.clone(),
            silence,
            plays: plays.filter(|_| silence.is_none()),
            machines,
            last: None,
        }
    }

    pub fn answer(&mut self, status: &Status, ask: &SoundAsk) -> Reply {
        match ask {
            SoundAsk::Show => {
                return Reply::Sounds(SoundReply::State(Box::new(self.state(status))));
            }
            SoundAsk::Set { change } => {
                if let murmur_proto::SoundChange::Machine { machine } = change {
                    self.chosen.clone_from(machine);
                }
                self.settings.change(change.clone());
            }
            SoundAsk::Volume { volume } => self.volumes.push((0, *volume)),
            _ => {}
        }
        Reply::Done
    }
}

/// What a client does by itself, or to show them.
pub fn is_open(ask: &SoundAsk) -> bool {
    matches!(
        ask,
        SoundAsk::Show | SoundAsk::Here { .. } | SoundAsk::Played { .. }
    )
}
