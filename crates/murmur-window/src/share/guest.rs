//! What the Human does about shared rooms. As a guest they only ask: the machine of the
//! owner decides each time, so every answer can be a no, and nothing typed is lost by it.

use murmur_core::{Address, Label};
use murmur_proto::{
    DialogReply, EntryId, Failure, GuestAct, GuestAnswer, GuestAsk, Item, Reply, Request, ShareAsk,
    ShareLevel, ShareReply,
};

use super::{Borrowed, To, Wait, words};
use crate::{action::Action, app::App, driving::Seat, overlays::Overlay, text};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Sharing {
    /// Proves who gives access, right before it is given.
    Password(Label),
    Give(Label, ShareLevel),
    End(Label),
    Guest(Box<Guesting>),
}

/// What a guest asked for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Guesting {
    /// Of the borrowed room.
    pub key: String,
    pub who: Address,
    /// Where the text is kept that was sent.
    pub text: Option<To>,
    /// What was answered.
    pub item: Option<EntryId>,
    /// The thing itself, as the owner is asked for it.
    pub wish: String,
    pub failed: String,
    pub done: String,
}

impl Sharing {
    pub fn failed(&self) -> String {
        match self {
            Self::Password(with) | Self::Give(with, _) => format!("{with} did not get access"),
            Self::End(with) => format!("The access of {with} did not end"),
            Self::Guest(guest) => guest.failed.clone(),
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::Password(_) => String::new(),
            Self::Give(with, level) => format!("{with} {} now", words::may(*level)),
            Self::End(with) => format!("The access of {with} ended"),
            Self::Guest(guest) => guest.done.clone(),
        }
    }
}

impl From<Sharing> for Action {
    fn from(sharing: Sharing) -> Self {
        Self::Share(sharing)
    }
}

/// An agent in the words of a sentence.
fn named(who: &Address) -> String {
    format!("{} on {}", who.agent, who.machine)
}

impl App {
    /// Why nothing can be asked there now, if that is so.
    pub(crate) fn not_now(&self, one: &Borrowed, machine: Option<&Label>) -> Option<String> {
        if let Some(blocked) = self.model.blocked() {
            return Some(blocked.into());
        }
        if one.is_ended() {
            return Some("Your access ended".into());
        }
        let is_open = match machine {
            Some(machine) => one.is_open_on(machine),
            None => one.how == super::How::Open,
        };
        let name = machine.map_or("The machine", Label::as_str);
        (!is_open).then(|| format!("{name} cannot be reached now"))
    }

    /// Why a card cannot be answered now. Until the next look it still waits there.
    pub(crate) fn guest_busy(&self, key: &str, item: EntryId) -> Option<String> {
        if self.shares.is_answered(key, item) {
            return Some("Your answer is on its way".into());
        }
        self.not_now(self.shares.one(key)?, None)
    }

    pub(crate) fn is_guest_sending(&self, key: &str, to: &To) -> bool {
        self.is_pending(|action| {
            let Action::Share(Sharing::Guest(guest)) = action else {
                return false;
            };
            guest.key == key && guest.text.as_ref() == Some(to)
        })
    }

    pub(crate) fn guest_act(&mut self, guest: Guesting, act: GuestAct) {
        let Some(room) = self.shares.one(&guest.key).map(|one| one.room.clone()) else {
            return;
        };
        if let Some(item) = guest.item {
            self.shares.answered.insert((guest.key.clone(), item));
        }
        let request = Request::Share(ShareAsk::Guest {
            machine: guest.who.machine.clone(),
            guest: GuestAsk::Act(act),
        });
        self.act_in(&room, Sharing::Guest(Box::new(guest)).into(), request);
    }

    fn may_answer_shared(&self, key: &str, item: EntryId) -> bool {
        self.guest_busy(key, item).is_none()
            && self.shares.is_steady()
            && crate::views::cards::is_steady(self)
    }

    /// Answers what Claude asks at somebody else's.
    pub(crate) fn answer_shared(&mut self, key: &str, item: &Item, reply: DialogReply) {
        let murmur_proto::Event::Dialog(dialog) = &item.event else {
            return;
        };
        if !self.may_answer_shared(key, item.id) {
            return;
        }
        let who = Address {
            agent: dialog.from.clone(),
            machine: item.machine.clone(),
        };
        let name = named(&who);
        let done = match &reply {
            DialogReply::Picks(_) => format!("Answered {name}"),
            DialogReply::Allow(true) => format!("Allowed it for {name}"),
            DialogReply::Allow(false) => format!("Denied it to {name}"),
        };
        let guest = Guesting {
            key: key.to_owned(),
            who,
            text: Some(To::Dialog(item.id)),
            item: Some(item.id),
            wish: String::new(),
            failed: format!("Your answer to {name} did not count"),
            done,
        };
        let dialog = item.id;
        self.guest_act(guest, GuestAct::Dialog { dialog, reply });
    }

    /// Whether a message goes on. `who` gets it, and `from` wrote it.
    pub(crate) fn decide_shared(
        &mut self,
        key: &str,
        item: &Item,
        (who, from): (Address, String),
        allow: bool,
    ) {
        if !self.may_answer_shared(key, item.id) {
            return;
        }
        let word = if allow { "Allowed" } else { "Denied" };
        let guest = Guesting {
            key: key.to_owned(),
            who,
            text: None,
            item: Some(item.id),
            wish: String::new(),
            failed: format!("The message from {from} was not answered"),
            done: format!("{word} the message from {from}"),
        };
        let message = item.id;
        self.guest_act(guest, GuestAct::Decide { message, allow });
    }

    pub(crate) fn reply_shared(
        &mut self,
        key: &str,
        item: &Item,
        who: Address,
        (text, is_typed): (&str, bool),
    ) {
        let text = text.trim().to_owned();
        if text.is_empty() || !self.may_answer_shared(key, item.id) {
            return;
        }
        let name = named(&who);
        let question = item.id;
        let guest = Guesting {
            key: key.to_owned(),
            who,
            text: is_typed.then_some(To::Question(question)),
            item: Some(question),
            wish: String::new(),
            failed: format!("{name} did not get your answer"),
            done: format!("Answered {name}"),
        };
        self.guest_act(guest, GuestAct::Reply { question, text });
    }

    pub(crate) fn write_shared(&mut self, key: &str, who: &Address) {
        let to = To::Agent(who.clone());
        let text = self.shares.text_for(key, &to).trim().to_owned();
        let one = self.shares.one(key);
        let is_off = one.is_none_or(|one| self.not_now(one, Some(&who.machine)).is_some());
        if text.is_empty() || is_off || self.is_guest_sending(key, &to) {
            return;
        }
        let guest = Guesting {
            key: key.to_owned(),
            who: who.clone(),
            text: Some(to),
            item: None,
            wish: String::new(),
            failed: format!("{who} did not get your message"),
            done: format!("Sent to {who}"),
        };
        let agent = who.agent.clone();
        self.guest_act(guest, GuestAct::Write { agent, text });
    }

    /// Returns the failure if it is still to be shown.
    pub(crate) fn share_refused(&mut self, sharing: &Sharing, failure: Failure) -> Option<Failure> {
        match sharing {
            Sharing::Password(_) | Sharing::Give(..) => {
                if let Some(Overlay::Give(sheet)) = &mut self.overlay {
                    sheet.refused(failure);
                    return None;
                }
                Some(failure)
            }
            Sharing::End(_) => Some(failure),
            Sharing::Guest(guest) => {
                if let Some(item) = guest.item {
                    self.shares.answered.remove(&(guest.key.clone(), item));
                }
                let one = self.shares.one(&guest.key);
                let owner = one.map_or_else(|| words::person(None), |one| one.owner());
                let has_text = one
                    .zip(guest.text.as_ref())
                    .is_some_and(|(one, to)| self.shares.texts(one).any(|kept| kept.to == *to));
                let kept = if has_text { ". Your text is kept" } else { "" };
                let title = format!("{}{kept}", guest.failed);
                self.notices
                    .problem(title, words::guest_failure(failure, &owner));
                None
            }
        }
    }

    /// Returns whether it is to be said that it was done.
    pub(crate) fn shared(&mut self, sharing: Sharing, reply: &Reply) -> bool {
        self.share_is_stale();
        let guest = match sharing {
            Sharing::Password(_) => {
                crate::overlays::give::proved(self);
                return false;
            }
            Sharing::Give(..) => {
                let is_it = |open: &mut Overlay| matches!(open, Overlay::Give(_));
                self.overlay.take_if(is_it);
                return true;
            }
            Sharing::End(_) => return true,
            Sharing::Guest(guest) => guest,
        };
        self.driving.read_again(&Seat {
            who: guest.who.clone(),
            shared: Some(guest.key.clone()),
        });
        let one = self.shares.one(&guest.key);
        let owner = one.map_or_else(|| words::person(None), |one| one.owner());
        let room = one.map_or_else(String::new, |one| one.room_name.clone());
        match reply {
            Reply::Share(ShareReply::Answer(GuestAnswer::AsksOwner(danger))) => {
                let wait = Wait {
                    key: guest.key,
                    who: guest.who,
                    danger: *danger,
                    what: guest.wish,
                    at: text::now(),
                };
                self.shares
                    .waits
                    .retain(|one| (&one.who, one.danger) != (&wait.who, wait.danger));
                self.shares.waits.push(wait);
                let words = format!("{owner} must say yes first. Nothing was done yet");
                self.notices.done(words, None);
                false
            }
            Reply::Share(ShareReply::Answer(GuestAnswer::Refused(refused))) => {
                let failure = words::refused(*refused, &owner, &room);
                self.share_refused(&Sharing::Guest(guest), failure);
                false
            }
            _ => {
                if let Some(to) = &guest.text {
                    self.shares.drop_text(&guest.key, to);
                }
                true
            }
        }
    }
}
