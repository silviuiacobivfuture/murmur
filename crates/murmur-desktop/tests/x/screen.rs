//! What is on the screen, and what the Human does with the mouse.

use x11rb_protocol::{protocol::xproto::*, x11_utils::Serialize};

use super::{ROOT, State};

const BAD_DRAWABLE: u8 = 9;

pub(super) fn tree(state: &mut State, client: u32) {
    let children = state.windows.keys().copied().filter(|id| *id != ROOT);
    let reply = QueryTreeReply {
        sequence: 0,
        length: 0,
        root: ROOT,
        parent: 0,
        children: children.collect(),
    };
    state.reply(client, reply.serialize());
}

pub(super) fn geometry(state: &mut State, client: u32, id: u32) {
    let Some(window) = state.windows.get(&id) else {
        return state.error(client, BAD_DRAWABLE, id);
    };
    let reply = GetGeometryReply {
        depth: 24,
        sequence: 0,
        length: 0,
        root: ROOT,
        x: window.x as i16,
        y: window.y as i16,
        width: window.width as u16,
        height: window.height as u16,
        border_width: 0,
    };
    state.reply(client, reply.serialize());
}

impl State {
    /// Presses the left button there, inside the window.
    pub fn press(&mut self, id: u32, x: i16, y: i16) {
        let client = self.windows[&id].client;
        let event = ButtonReleaseEvent {
            response_type: BUTTON_RELEASE_EVENT,
            detail: 1,
            sequence: 0,
            time: 1,
            root: ROOT,
            event: id,
            child: 0,
            root_x: x,
            root_y: y,
            event_x: x,
            event_y: y,
            state: KeyButMask::BUTTON1,
            same_screen: true,
        };
        self.event(client, event.serialize());
    }

    /// Windows that belong to no window manager, of the program under test.
    pub fn cards(&self) -> Vec<u32> {
        let is_card = |id: &&u32| {
            let window = &self.windows[*id];
            window.override_redirect && window.client != 0
        };
        self.windows.keys().filter(is_card).copied().collect()
    }
}
