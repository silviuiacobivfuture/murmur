//! The password and the PIN that new rooms can begin with. Nobody can read them.

use murmur_proto::{DefaultsAsk, Reply, Secret};

use super::failure;

#[derive(Default)]
pub struct Kept {
    pub password: Option<String>,
    pub pin: Option<String>,
}

impl Kept {
    pub fn answer(&mut self, ask: &DefaultsAsk) -> Reply {
        let (kept, new, current) = match ask {
            DefaultsAsk::Show => {
                return Reply::Defaults {
                    password: self.password.is_some(),
                    pin: self.pin.is_some(),
                };
            }
            DefaultsAsk::Windows { .. } => return Reply::Done,
            DefaultsAsk::Password { new, current } => (&mut self.password, new, current),
            DefaultsAsk::Pin { new, current } => (&mut self.pin, new, current),
        };
        let given = current.as_ref().map(|Secret(text)| text);
        if kept.is_some() && kept.as_ref() != given {
            return failure(
                "defaults.wrong",
                "that is not the one until now",
                "it differs from the one that is set",
                "type the one until now, then the new one",
            );
        }
        *kept = new.as_ref().map(|Secret(text)| text.clone());
        Reply::Done
    }
}
