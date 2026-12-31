//! What waits until the PIN is typed or set.

use super::*;

/// Asks for the first PIN of the shown room, without which this cannot be done.
pub fn set_first(overlay: &mut Option<Overlay>, action: Action, request: Request) {
    if let Some(Overlay::Pin(prompt)) = overlay
        && let Purpose::First(held) = &mut prompt.purpose
    {
        held.push((action, request));
        return;
    }
    let prompt = PinPrompt::new(Purpose::First(vec![(action, request)]));
    *overlay = Some(Overlay::Pin(prompt));
}

/// Keeps an action until the PIN is given, and asks for it.
pub fn hold(overlay: &mut Option<Overlay>, room: Option<String>, action: Action, request: Request) {
    if let Some(prompt) = of(overlay, room.as_deref())
        && let Purpose::Unlock(held) = &mut prompt.purpose
    {
        held.push((action, request));
        return;
    }
    let mut prompt = PinPrompt::new(Purpose::Unlock(vec![(action, request)]));
    prompt.room = room;
    prompt.under = overlay.take().map(Box::new);
    *overlay = Some(Overlay::Pin(prompt));
}

/// The open question for the PIN of a room. That of another one can be above
/// it.
pub fn of<'a>(overlay: &'a mut Option<Overlay>, room: Option<&str>) -> Option<&'a mut PinPrompt> {
    let mut next = overlay.as_mut();
    while let Some(Overlay::Pin(prompt)) = next {
        if prompt.room.as_deref() == room {
            return Some(prompt);
        }
        next = prompt.under.as_deref_mut();
    }
    None
}

/// Takes that question away. What is above and below it stays.
pub fn take(overlay: &mut Option<Overlay>, room: Option<&str>) -> Option<PinPrompt> {
    let Some(Overlay::Pin(mut prompt)) = overlay.take_if(|open| matches!(open, Overlay::Pin(_)))
    else {
        return None;
    };
    let mut under = prompt.under.take().map(|under| *under);
    if prompt.room.as_deref() == room {
        *overlay = under;
        return Some(prompt);
    }
    let found = take(&mut under, room);
    prompt.under = under.map(Box::new);
    *overlay = Some(Overlay::Pin(prompt));
    found
}

/// Opens a dialog for something that needs the PIN, after asking for it.
pub fn before(app: &mut App, dialog: Overlay) {
    app.overlay = Some(if app.model.is_locked() {
        Overlay::Pin(PinPrompt::unlock().and_then(Then::Open(Box::new(dialog))))
    } else {
        dialog
    });
}

impl App {
    /// Asks for the PIN, or forgets that it was given.
    pub(crate) fn toggle_lock(&mut self) {
        if self.model.is_locked() {
            self.overlay = Some(Overlay::Pin(PinPrompt::unlock()));
        } else if self.model.unlocked {
            // Shown at once. The connection closes as soon as it is free.
            self.link.lock();
            self.model.unlocked = false;
        }
    }
}
