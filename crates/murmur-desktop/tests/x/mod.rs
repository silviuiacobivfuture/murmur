//! A small X server for tests: enough of the protocol for the clipboard and
//! the badge, over TCP on this computer, without a screen. It shows that
//! requests are valid and arrive in the right order. It cannot show how a real
//! server, compositor or window manager displays the result.
#![allow(dead_code)]

mod requests;
mod screen;
mod setup;

use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex, MutexGuard},
    thread,
};

use x11rb_protocol::{
    protocol::{Request, xproto::Rectangle},
    x11_utils::{BigRequests, ExtInfoProvider, ExtensionInformation, parse_request_header},
};

pub type Atom = u32;

#[derive(Default, Clone)]
pub struct Window {
    pub client: u32,
    pub masks: HashMap<u32, u32>,
    pub properties: HashMap<Atom, (Atom, u8, Vec<u8>)>,
    pub override_redirect: bool,
    pub mapped: bool,
    pub depth: u8,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub input_shape: Option<Vec<Rectangle>>,
    pub bounding_shape: Option<Vec<Rectangle>>,
    pub image: Vec<u8>,
}

pub struct Client {
    stream: TcpStream,
    sequence: u16,
}

#[derive(Default)]
pub struct State {
    pub atoms: Vec<String>,
    pub windows: HashMap<u32, Window>,
    pub selections: HashMap<Atom, u32>,
    pub clients: HashMap<u32, Client>,
    next_client: u32,
    pub pointer: (i16, i16),
    pub monitors: Vec<(i16, i16, u16, u16)>,
    /// The name of every request that arrived.
    pub log: Vec<String>,
}

pub struct Server {
    pub display: String,
    state: Arc<Mutex<State>>,
}

pub const ROOT: u32 = 1;
pub const RGB: u32 = 2;
pub const ARGB: u32 = 3;
/// Stands for windows of other programs.
pub const OTHER: u32 = 10;

const PREDEFINED: [(Atom, &str); 9] = [
    (1, "PRIMARY"),
    (4, "ATOM"),
    (6, "CARDINAL"),
    (19, "INTEGER"),
    (23, "RESOURCE_MANAGER"),
    (31, "STRING"),
    (33, "WINDOW"),
    (39, "WM_NAME"),
    (67, "WM_CLASS"),
];

impl State {
    pub fn atom(&mut self, name: &str) -> Atom {
        if let Some((atom, _)) = PREDEFINED.iter().find(|(_, known)| *known == name) {
            return *atom;
        }
        let at = self.atoms.iter().position(|known| known == name);
        let at = at.unwrap_or_else(|| {
            self.atoms.push(name.into());
            self.atoms.len() - 1
        });
        100 + at as u32
    }

    fn atom_name(&self, atom: Atom) -> Option<String> {
        let known = PREDEFINED.iter().find(|(known, _)| *known == atom);
        known.map(|(_, name)| (*name).to_owned()).or_else(|| {
            let at = usize::try_from(atom.checked_sub(100)?).ok()?;
            self.atoms.get(at).cloned()
        })
    }

    pub fn set32(&mut self, window: u32, property: &str, kind: &str, values: &[u32]) {
        let (property, kind) = (self.atom(property), self.atom(kind));
        let bytes = values
            .iter()
            .flat_map(|value| value.to_ne_bytes())
            .collect();
        let window = self.windows.entry(window).or_default();
        window.properties.insert(property, (kind, 32, bytes));
    }

    /// The badge's window, if there is one.
    pub fn badge(&self) -> Option<&Window> {
        self.windows
            .values()
            .find(|window| window.override_redirect)
    }

    fn send(&mut self, client: u32, packet: &[u8]) {
        if let Some(client) = self.clients.get_mut(&client) {
            let _ = client.stream.write_all(packet);
        }
    }

    /// Fills in what is the same in every reply.
    fn reply(&mut self, client: u32, bytes: impl AsRef<[u8]>) {
        let mut packet = bytes.as_ref().to_vec();
        packet.resize(packet.len().max(32).next_multiple_of(4), 0);
        let length = (packet.len() as u32 - 32) / 4;
        packet[4..8].copy_from_slice(&length.to_ne_bytes());
        self.stamp(client, &mut packet);
        self.send(client, &packet);
    }

    fn event(&mut self, client: u32, bytes: impl AsRef<[u8]>) {
        let mut packet = bytes.as_ref().to_vec();
        packet.resize(32, 0);
        self.stamp(client, &mut packet);
        self.send(client, &packet);
    }

    fn error(&mut self, client: u32, code: u8, value: u32) {
        let mut packet = vec![0, code, 0, 0];
        packet.extend(value.to_ne_bytes());
        packet.resize(32, 0);
        self.stamp(client, &mut packet);
        self.send(client, &packet);
    }

    fn stamp(&self, client: u32, packet: &mut [u8]) {
        let sequence = self.clients.get(&client).map_or(0, |c| c.sequence);
        packet[2..4].copy_from_slice(&sequence.to_ne_bytes());
    }

    fn remove_client(&mut self, client: u32) {
        self.clients.remove(&client);
        self.windows
            .retain(|id, w| w.client != client || *id <= 100);
        let windows = &self.windows;
        self.selections
            .retain(|_, owner| windows.contains_key(owner));
    }
}

/// The extensions this server has, by major opcode.
pub struct Extensions;

pub const EXTENSIONS: [(&str, u8, u8); 3] = [
    ("SHAPE", 130, 64),
    ("RANDR", 131, 89),
    ("BIG-REQUESTS", 132, 0),
];

impl ExtInfoProvider for Extensions {
    fn get_from_major_opcode(&self, major: u8) -> Option<(&str, ExtensionInformation)> {
        let (name, major_opcode, first_event) = EXTENSIONS.into_iter().find(|e| e.1 == major)?;
        let information = ExtensionInformation {
            major_opcode,
            first_event,
            first_error: 0,
        };
        Some((name, information))
    }
    fn get_from_event_code(&self, _: u8) -> Option<(&str, ExtensionInformation)> {
        None
    }
    fn get_from_error_code(&self, _: u8) -> Option<(&str, ExtensionInformation)> {
        None
    }
}

impl Server {
    pub fn start() -> Self {
        let (number, listener) = (60..400)
            .find_map(|n| Some((n, TcpListener::bind(("127.0.0.1", 6000 + n)).ok()?)))
            .expect("no free port");
        let mut state = State {
            monitors: vec![(0, 0, 1920, 1080)],
            pointer: (100, 100),
            ..State::default()
        };
        for id in [ROOT, OTHER] {
            state.windows.insert(id, Window::default());
        }
        let state = Arc::new(Mutex::new(state));
        let shared = state.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = shared.clone();
                thread::spawn(move || serve(stream, &state));
            }
        });
        Self {
            display: format!("127.0.0.1:{number}"),
            state,
        }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

fn serve(mut stream: TcpStream, state: &Mutex<State>) -> Option<()> {
    let _ = stream.set_nodelay(true);
    setup::handshake(&mut stream)?;
    let client = {
        let mut state = state.lock().unwrap();
        state.next_client += 1;
        let client = state.next_client;
        let writer = stream.try_clone().ok()?;
        state.clients.insert(
            client,
            Client {
                stream: writer,
                sequence: 0,
            },
        );
        client
    };
    let _ = stream.write_all(&setup::answer(client));
    while let Some(packet) = read_request(&mut stream) {
        let (header, body) = parse_request_header(&packet, BigRequests::Enabled).unwrap();
        let mut state = state.lock().unwrap();
        if let Some(client) = state.clients.get_mut(&client) {
            client.sequence = client.sequence.wrapping_add(1);
        }
        let request = Request::parse(header, body, &mut Vec::new(), &Extensions).unwrap();
        let name = format!("{request:?}");
        let name = name.split(['(', ' ']).next().unwrap_or_default().to_owned();
        state.log.push(name);
        state.handle(client, request);
    }
    state.lock().unwrap().remove_client(client);
    Some(())
}

fn read_request(stream: &mut TcpStream) -> Option<Vec<u8>> {
    let mut packet = vec![0; 4];
    stream.read_exact(&mut packet).ok()?;
    let mut words = usize::from(u16::from_ne_bytes([packet[2], packet[3]]));
    if words == 0 {
        let mut long = [0; 4];
        stream.read_exact(&mut long).ok()?;
        packet.extend(long);
        words = u32::from_ne_bytes(long) as usize;
    }
    let start = packet.len();
    packet.resize(words * 4, 0);
    stream.read_exact(&mut packet[start..]).ok()?;
    Some(packet)
}
