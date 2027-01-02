//! What each request does.

use x11rb_protocol::{
    protocol::{Request, bigreq, randr, shape, xproto::*},
    x11_utils::Serialize,
};

use super::{EXTENSIONS, State, Window};

const BAD_WINDOW: u8 = 3;
const BAD_ATOM: u8 = 5;

impl State {
    pub(super) fn handle(&mut self, client: u32, request: Request<'_>) {
        match request {
            Request::BigreqEnable(_) => {
                let reply = bigreq::EnableReply {
                    sequence: 0,
                    length: 0,
                    maximum_request_length: 4 << 20,
                };
                self.reply(client, reply.serialize());
            }
            Request::QueryExtension(request) => {
                let found = EXTENSIONS.iter().find(|e| e.0.as_bytes() == &*request.name);
                let reply = QueryExtensionReply {
                    sequence: 0,
                    length: 0,
                    present: found.is_some(),
                    major_opcode: found.map_or(0, |e| e.1),
                    first_event: found.map_or(0, |e| e.2),
                    first_error: 0,
                };
                self.reply(client, reply.serialize());
            }
            Request::InternAtom(request) => {
                let atom = self.atom(&String::from_utf8_lossy(&request.name));
                self.reply(
                    client,
                    InternAtomReply {
                        sequence: 0,
                        length: 0,
                        atom,
                    }
                    .serialize(),
                );
            }
            Request::GetAtomName(request) => match self.atom_name(request.atom) {
                Some(name) => {
                    let name = name.into_bytes();
                    self.reply(
                        client,
                        GetAtomNameReply {
                            sequence: 0,
                            length: 0,
                            name,
                        }
                        .serialize(),
                    );
                }
                None => self.error(client, BAD_ATOM, request.atom),
            },
            Request::CreateWindow(request) => {
                let values = &request.value_list;
                let window = Window {
                    client,
                    masks: [(client, values.event_mask.map_or(0, u32::from))].into(),
                    override_redirect: values.override_redirect == Some(1),
                    depth: request.depth,
                    width: request.width.into(),
                    height: request.height.into(),
                    ..Window::default()
                };
                self.windows.insert(request.wid, window);
            }
            Request::ChangeWindowAttributes(request) => {
                let mask = request.value_list.event_mask;
                match (self.windows.get_mut(&request.window), mask) {
                    (Some(window), Some(mask)) => {
                        window.masks.insert(client, mask.into());
                    }
                    (Some(_), None) => {}
                    (None, _) => self.error(client, BAD_WINDOW, request.window),
                }
            }
            Request::DestroyWindow(request) => {
                if self.windows.remove(&request.window).is_some() {
                    self.selections.retain(|_, owner| *owner != request.window);
                    let event = DestroyNotifyEvent {
                        response_type: DESTROY_NOTIFY_EVENT,
                        sequence: 0,
                        event: request.window,
                        window: request.window,
                    };
                    self.event(client, event.serialize());
                }
            }
            Request::MapWindow(request) => {
                if let Some(window) = self.windows.get_mut(&request.window) {
                    window.mapped = true;
                }
            }
            Request::ConfigureWindow(request) => {
                let values = &request.value_list;
                if let Some(window) = self.windows.get_mut(&request.window) {
                    window.x = values.x.unwrap_or(window.x);
                    window.y = values.y.unwrap_or(window.y);
                    window.width = values.width.unwrap_or(window.width);
                    window.height = values.height.unwrap_or(window.height);
                }
            }
            Request::GetWindowAttributes(request) => self.attributes(client, request.window),
            Request::ChangeProperty(request) => self.change_property(client, &request),
            Request::GetProperty(request) => self.get_property(client, &request),
            Request::DeleteProperty(request) => self.delete(request.window, request.property),
            Request::SetSelectionOwner(request) => {
                let new = request.owner;
                let old = self.selections.insert(request.selection, new).unwrap_or(0);
                if new == 0 {
                    self.selections.remove(&request.selection);
                }
                if old != 0
                    && old != new
                    && let Some(window) = self.windows.get(&old)
                {
                    let event = SelectionClearEvent {
                        response_type: SELECTION_CLEAR_EVENT,
                        sequence: 0,
                        time: 1,
                        owner: old,
                        selection: request.selection,
                    };
                    self.event(window.client, event.serialize());
                }
            }
            Request::GetSelectionOwner(request) => {
                let owner = self
                    .selections
                    .get(&request.selection)
                    .copied()
                    .unwrap_or(0);
                self.reply(
                    client,
                    GetSelectionOwnerReply {
                        sequence: 0,
                        length: 0,
                        owner,
                    }
                    .serialize(),
                );
            }
            Request::ConvertSelection(request) => self.convert(client, &request),
            Request::SendEvent(request) => {
                if let Some(window) = self.windows.get(&request.destination) {
                    let mut event = request.event.to_vec();
                    event[0] |= 0x80;
                    self.event(window.client, event);
                }
            }
            Request::QueryPointer(_) => {
                let (x, y) = self.pointer;
                let reply = QueryPointerReply {
                    same_screen: true,
                    sequence: 0,
                    length: 0,
                    root: super::ROOT,
                    child: 0,
                    root_x: x,
                    root_y: y,
                    win_x: x,
                    win_y: y,
                    mask: KeyButMask::default(),
                };
                self.reply(client, reply.serialize());
            }
            Request::GetInputFocus(_) => {
                let reply = GetInputFocusReply {
                    revert_to: InputFocus::NONE,
                    sequence: 0,
                    length: 0,
                    focus: super::ROOT,
                };
                self.reply(client, reply.serialize());
            }
            Request::PutImage(request) => {
                let (w, h) = (u32::from(request.width), u32::from(request.height));
                assert_eq!(request.data.len() as u32, w * h * 4, "wrong image size");
                if let Some(window) = self.windows.get_mut(&request.drawable) {
                    assert_eq!(request.depth, window.depth, "BadMatch");
                    window.image = request.data.to_vec();
                }
            }
            Request::RandrQueryVersion(_) => {
                let reply = randr::QueryVersionReply {
                    sequence: 0,
                    length: 0,
                    major_version: 1,
                    minor_version: 6,
                };
                self.reply(client, reply.serialize());
            }
            Request::RandrGetMonitors(_) => self.monitors(client),
            Request::ShapeRectangles(request) => {
                if let Some(window) = self.windows.get_mut(&request.destination_window) {
                    let shape = Some(request.rectangles.to_vec());
                    if request.destination_kind == shape::SK::INPUT {
                        window.input_shape = shape;
                    } else {
                        window.bounding_shape = shape;
                    }
                }
            }
            Request::QueryTree(_) => super::screen::tree(self, client),
            Request::GetGeometry(request) => {
                super::screen::geometry(self, client, request.drawable);
            }
            Request::CreateColormap(_) | Request::CreateGC(_) | Request::FreeGC(_) => {}
            // It answers one request after the other anyway.
            Request::GrabServer(_) | Request::UngrabServer(_) => {}
            other => panic!("the test server does not know {other:?}"),
        }
    }

    fn attributes(&mut self, client: u32, id: u32) {
        let Some(window) = self.windows.get(&id) else {
            return self.error(client, BAD_WINDOW, id);
        };
        let reply = GetWindowAttributesReply {
            backing_store: BackingStore::NOT_USEFUL,
            sequence: 0,
            length: 3,
            visual: super::RGB,
            class: WindowClass::INPUT_OUTPUT,
            bit_gravity: Gravity::NORTH_WEST,
            win_gravity: Gravity::NORTH_WEST,
            backing_planes: 0,
            backing_pixel: 0,
            save_under: false,
            map_is_installed: true,
            map_state: if window.mapped {
                MapState::VIEWABLE
            } else {
                MapState::UNMAPPED
            },
            override_redirect: window.override_redirect,
            colormap: 5,
            all_event_masks: EventMask::NO_EVENT,
            your_event_mask: EventMask::NO_EVENT,
            do_not_propagate_mask: EventMask::NO_EVENT,
        };
        self.reply(client, reply.serialize());
    }

    fn change_property(&mut self, client: u32, request: &ChangePropertyRequest<'_>) {
        let Some(window) = self.windows.get_mut(&request.window) else {
            return self.error(client, BAD_WINDOW, request.window);
        };
        let value = (request.type_, request.format, request.data.to_vec());
        window.properties.insert(request.property, value);
        self.property_event(request.window, request.property, Property::NEW_VALUE);
    }

    fn get_property(&mut self, client: u32, request: &GetPropertyRequest) {
        let Some(window) = self.windows.get(&request.window) else {
            return self.error(client, BAD_WINDOW, request.window);
        };
        let mut reply = GetPropertyReply {
            format: 0,
            sequence: 0,
            length: 0,
            type_: 0,
            bytes_after: 0,
            value_len: 0,
            value: Vec::new(),
        };
        if let Some((kind, format, bytes)) = window.properties.get(&request.property) {
            (reply.type_, reply.format) = (*kind, *format);
            let from = (request.long_offset as usize * 4).min(bytes.len());
            let size = (request.long_length as usize).saturating_mul(4);
            let to = from.saturating_add(size).min(bytes.len());
            reply.value = bytes[from..to].to_vec();
            reply.value_len = (reply.value.len() / usize::from(format / 8)) as u32;
            reply.bytes_after = (bytes.len() - to) as u32;
        }
        let gone = request.delete && reply.type_ != 0 && reply.bytes_after == 0;
        self.reply(client, reply.serialize());
        if gone {
            self.delete(request.window, request.property);
        }
    }

    fn delete(&mut self, id: u32, property: u32) {
        let removed = self
            .windows
            .get_mut(&id)
            .and_then(|w| w.properties.remove(&property));
        if removed.is_some() {
            self.property_event(id, property, Property::DELETE);
        }
    }

    fn property_event(&mut self, id: u32, atom: u32, state: Property) {
        let event = PropertyNotifyEvent {
            response_type: PROPERTY_NOTIFY_EVENT,
            sequence: 0,
            window: id,
            atom,
            time: 1,
            state,
        };
        let wants = |mask: u32| mask & u32::from(EventMask::PROPERTY_CHANGE) != 0;
        let masks = self
            .windows
            .get(&id)
            .map(|w| w.masks.clone())
            .unwrap_or_default();
        for (client, _) in masks.into_iter().filter(|(_, mask)| wants(*mask)) {
            self.event(client, event.serialize());
        }
    }

    fn convert(&mut self, client: u32, request: &ConvertSelectionRequest) {
        let owner = self
            .selections
            .get(&request.selection)
            .copied()
            .unwrap_or(0);
        if let Some(window) = self.windows.get(&owner) {
            let event = SelectionRequestEvent {
                response_type: SELECTION_REQUEST_EVENT,
                sequence: 0,
                time: request.time,
                owner,
                requestor: request.requestor,
                selection: request.selection,
                target: request.target,
                property: request.property,
            };
            return self.event(window.client, event.serialize());
        }
        let event = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property: 0,
        };
        self.event(client, event.serialize());
    }

    fn monitors(&mut self, client: u32) {
        let monitor = |(x, y, width, height): &(i16, i16, u16, u16)| randr::MonitorInfo {
            name: 100,
            primary: false,
            automatic: true,
            x: *x,
            y: *y,
            width: *width,
            height: *height,
            width_in_millimeters: 1,
            height_in_millimeters: 1,
            outputs: Vec::new(),
        };
        let reply = randr::GetMonitorsReply {
            sequence: 0,
            length: 0,
            timestamp: 1,
            n_outputs: 0,
            monitors: self.monitors.iter().map(monitor).collect(),
        };
        self.reply(client, reply.serialize());
    }
}
