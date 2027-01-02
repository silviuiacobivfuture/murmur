//! A small Plane on this machine that does what version 1.4.1 does, and that can
//! be told to answer wrongly.

#![allow(dead_code)]

mod modules;
mod parts;
pub mod plane;

use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use murmur_plane::{Address, ApiKey, Id, InProject, Limits, Plane};
use serde_json::Value;

pub use plane::World;

/// What goes wrong with one request.
#[derive(Debug, Clone)]
pub enum Fault {
    /// Nothing; to let one pass before the next fault.
    None,
    /// The connection ends before Plane does anything.
    LostBefore,
    /// Plane does it, but nobody hears of it.
    LostAfter,
    /// Plane does it, but only this answer arrives.
    Instead(&'static str),
    /// This answer, and Plane does nothing.
    Only(String),
    /// Plane does it after a pause.
    Slow(Duration),
}

#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub key: Option<String>,
    pub body: Value,
}

pub struct Fake {
    pub address: String,
    pub key: String,
    pub world: Arc<Mutex<World>>,
    seen: Arc<Mutex<Vec<Seen>>>,
    faults: Arc<Mutex<VecDeque<(&'static str, Fault)>>>,
    is_down: Arc<AtomicBool>,
}

pub fn id(number: u32) -> Id {
    format!("00000000-0000-4000-8000-{number:012}")
        .parse()
        .unwrap()
}

pub const PROJECT: u32 = 1;

/// Short pauses, so that tests are quick.
pub fn quick() -> Limits {
    Limits {
        connect: Duration::from_secs(5),
        answer: Duration::from_secs(5),
        pause: Duration::from_millis(5),
        per_minute: 10_000,
        ..Limits::default()
    }
}

impl Fake {
    pub fn start() -> Self {
        use std::sync::atomic::AtomicU32;
        // Clients with the same key share a count, which tests must not.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let fake = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            key: format!("plane_api_secret{}", NEXT.fetch_add(1, Ordering::Relaxed)),
            world: Arc::new(Mutex::new(World::new())),
            seen: Arc::default(),
            faults: Arc::default(),
            is_down: Arc::default(),
        };
        fake.world.lock().unwrap().key.clone_from(&fake.key);
        let (world, seen, faults) = (fake.world.clone(), fake.seen.clone(), fake.faults.clone());
        let is_down = fake.is_down.clone();
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if is_down.load(Ordering::Relaxed) {
                    continue;
                }
                let (world, seen, faults) = (world.clone(), seen.clone(), faults.clone());
                thread::spawn(move || serve(stream, &world, &seen, &faults));
            }
        });
        fake
    }

    /// While it is down, every connection ends at once.
    pub fn set_down(&self, is_down: bool) {
        self.is_down.store(is_down, Ordering::Relaxed);
    }

    /// The next request with this method goes wrong; several queue up.
    pub fn fault(&self, method: &'static str, fault: Fault) {
        self.faults.lock().unwrap().push_back((method, fault));
    }

    pub fn only(&self, method: &'static str, status: &str, headers: &str, body: &str) {
        self.fault(method, Fault::Only(answer(status, headers, body)));
    }

    pub fn plane_with(&self, limits: Limits) -> Plane {
        let address = Address::parse(&self.address).unwrap();
        Plane::with(address, ApiKey::new(&self.key).unwrap(), None, limits).unwrap()
    }

    pub fn plane(&self) -> Plane {
        self.plane_with(quick())
    }

    pub fn project(&self) -> InProject {
        self.plane().workspace("team").unwrap().project(id(PROJECT))
    }

    /// The requests since the last time this was asked.
    pub fn seen(&self) -> Vec<Seen> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }

    pub fn count(&self, method: &str) -> usize {
        self.seen()
            .iter()
            .filter(|one| one.method == method)
            .count()
    }
}

pub fn answer(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
         connection: close\r\n{headers}\r\n{body}",
        body.len()
    )
}

/// Reads one request. `None` if the connection ended before.
pub fn request(stream: &mut impl Read) -> Option<Seen> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split(' ');
    let (method, path) = (parts.next()?.to_owned(), parts.next()?.to_owned());
    let (mut key, mut length) = (None, 0);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            break;
        };
        match name.to_ascii_lowercase().as_str() {
            "x-api-key" => key = Some(value.to_owned()),
            "content-length" => length = value.parse().ok()?,
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(Seen {
        method,
        path,
        key,
        body: serde_json::from_slice(&body).unwrap_or(Value::Null),
    })
}

fn serve(
    mut stream: TcpStream,
    world: &Mutex<World>,
    seen: &Mutex<Vec<Seen>>,
    faults: &Mutex<VecDeque<(&'static str, Fault)>>,
) {
    let Some(request) = request(&mut stream) else {
        return;
    };
    seen.lock().unwrap().push(request.clone());
    let fault = {
        let mut faults = faults.lock().unwrap();
        let next = faults
            .iter()
            .position(|(method, _)| *method == request.method);
        next.and_then(|at| faults.remove(at))
            .map(|(_, fault)| fault)
    };
    let handle = || {
        let (status, body) = world.lock().unwrap().handle(&request);
        let body = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        answer(&format!("{status} X"), "", &body)
    };
    let text = match fault {
        None | Some(Fault::None) => handle(),
        Some(Fault::LostBefore) => return,
        Some(Fault::LostAfter) => {
            handle();
            return;
        }
        Some(Fault::Instead(text)) => {
            handle();
            text.to_owned()
        }
        Some(Fault::Only(text)) => text,
        Some(Fault::Slow(pause)) => {
            thread::sleep(pause);
            handle()
        }
    };
    let _ = stream.write_all(text.as_bytes());
    let _ = stream.flush();
}
