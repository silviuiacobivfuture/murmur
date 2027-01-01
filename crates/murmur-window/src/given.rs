//! Files that the Human gives to a message, before it is sent: what each of them is, and
//! whether it can be sent. What was pasted without being a file becomes one here.
//!
//! Nothing here blocks a frame. Disks and large pictures are read beside it.

mod write;

use std::{
    collections::HashMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use image::{ImageReader, Limits, imageops};

use self::write::write;
use crate::text;

/// A file can go away or change while a message is written.
const AGAIN: Duration = Duration::from_secs(2);
/// What is not shown any more is forgotten, since a picture takes up memory.
const FORGOTTEN: Duration = Duration::from_secs(60);
/// What was pasted and never sent. A message that is just sent may still need it.
const LEFT: Duration = Duration::from_secs(10 * 60);
const MAX_PICTURE: u64 = 32 * 1024 * 1024;
const MAX_SIDE: u32 = 20_000;
const MAX_MEMORY: u64 = 256 * 1024 * 1024;
/// Pixels of the longer side.
const SMALL: u32 = 132;
/// How much of a text is read.
const MAX_READ: u64 = 1024 * 1024;
const PICTURES: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "avif", "heic", "svg",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    Gone,
    Unreadable,
    /// Such as a device.
    NoFile,
    /// It was pasted, and there was no place for it.
    NotKept,
    Empty,
}

impl Problem {
    pub fn words(self) -> &'static str {
        match self {
            Self::Gone => "It is not there any more",
            Self::Unreadable => "murmur may not read it",
            Self::NoFile => "Only files and folders can be sent",
            Self::NotKept => "murmur could not store it. Is the disk full?",
            Self::Empty => "This file is empty",
        }
    }

    pub fn stops(self) -> bool {
        self != Self::Empty
    }
}

#[derive(Clone)]
pub struct Copies {
    pub size: [u32; 2],
    pub small: TextureHandle,
}

#[derive(Clone)]
pub enum Kind {
    /// Without copies if murmur cannot read it.
    Picture(Option<Copies>),
    /// With its lines, if it is not too long to count them.
    Text(Option<usize>),
    Folder,
    Other,
}

#[derive(Clone)]
pub struct Fact {
    pub kind: Kind,
    pub size: u64,
    pub problem: Option<Problem>,
}

impl Fact {
    fn wrong(problem: Problem) -> Self {
        Self {
            kind: Kind::Other,
            size: 0,
            problem: Some(problem),
        }
    }

    /// The second line of its card.
    pub fn about(&self) -> String {
        let size = text::size(self.size);
        match &self.kind {
            Kind::Folder => "Folder".into(),
            Kind::Picture(Some(copies)) => {
                let [width, height] = copies.size;
                format!("Picture, {width} × {height}, {size}")
            }
            Kind::Picture(None) => format!("Picture, {size}"),
            Kind::Text(Some(lines)) => {
                let lines = text::plural(*lines as u64, "line", "lines");
                format!("Text, {lines}, {size}")
            }
            Kind::Text(None) => format!("Text, {size}"),
            Kind::Other => format!("File, {size}"),
        }
    }
}

/// The size of a file and when it was changed.
type Stamp = Option<(u64, Option<SystemTime>)>;

struct Known {
    fact: Option<Fact>,
    stamp: Stamp,
    looked: Instant,
    shown: Instant,
    /// Somebody looks at it, or writes it, now.
    is_busy: bool,
}

/// What was pasted without being a file.
pub enum Pasted {
    Picture(Arc<ColorImage>),
    Text(String),
    /// A picture that is one of these files already.
    Png(Arc<Vec<u8>>),
    /// Any other file, complete.
    File(Vec<u8>),
}

type All = HashMap<PathBuf, Known>;

pub struct Given {
    /// For what was pasted.
    folder: PathBuf,
    known: Arc<Mutex<All>>,
}

fn lock(known: &Mutex<All>) -> MutexGuard<'_, All> {
    known.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Given {
    /// Beside the settings of the window.
    pub fn new(preferences: Option<&Path>) -> Self {
        let beside = preferences.map(|path| path.with_file_name("pasted"));
        let own = format!("murmur-pasted-{}", std::process::id());
        Self {
            folder: beside.unwrap_or_else(|| std::env::temp_dir().join(own)),
            known: Arc::default(),
        }
    }

    /// Deletes what was pasted before and is in no message any more.
    pub fn clean(&self, kept: Vec<PathBuf>) {
        let folder = self.folder.clone();
        std::thread::spawn(move || {
            for file in fs::read_dir(folder).into_iter().flatten().flatten() {
                let changed = file.metadata().and_then(|about| about.modified());
                let age = changed.ok().and_then(|at| at.elapsed().ok());
                if !kept.contains(&file.path()) && age.is_some_and(|age| age > LEFT) {
                    let _ = fs::remove_file(file.path());
                }
            }
        });
    }

    /// What is known about a file. It is looked at again now and then.
    pub fn fact(&self, ctx: &egui::Context, path: &Path) -> Option<Fact> {
        let mut all = lock(&self.known);
        let now = Instant::now();
        if let Some(known) = all.get_mut(path) {
            known.shown = now;
            if known.is_busy || known.looked.elapsed() < AGAIN {
                return known.fact.clone();
            }
            known.is_busy = true;
        } else {
            all.retain(|_, known| known.is_busy || known.shown.elapsed() < FORGOTTEN);
            all.insert(path.to_owned(), Known::busy(now));
        }
        let before = all.get(path);
        let (stamp, fact) = before.map_or((None, None), |known| (known.stamp, known.fact.clone()));
        drop(all);
        let (known, ctx, path) = (self.known.clone(), ctx.clone(), path.to_owned());
        std::thread::spawn(move || look(&known, &ctx, &path, stamp));
        fact
    }

    /// Why these files cannot be sent now.
    pub fn blocked(&self, files: &[PathBuf]) -> Option<&'static str> {
        let all = lock(&self.known);
        let known = || files.iter().filter_map(|file| all.get(file));
        let is_wrong = |known: &Known| {
            let problem = known.fact.as_ref().and_then(|fact| fact.problem);
            problem.is_some_and(Problem::stops)
        };
        if known().any(is_wrong) {
            return Some("A file cannot be sent. Remove it first");
        }
        let is_written = |known: &Known| known.is_busy && known.fact.is_none();
        known().any(is_written).then_some("A file is not ready yet")
    }

    /// Makes a file of what was pasted. Returns where it will be in a moment.
    pub fn keep(&self, ctx: &egui::Context, pasted: Pasted) -> PathBuf {
        let (word, end) = match &pasted {
            Pasted::Picture(_) | Pasted::Png(_) | Pasted::File(_) => ("Picture", ".png"),
            Pasted::Text(_) => ("Pasted text", ".txt"),
        };
        let name = format!("{word} {}", text::for_file(text::now()));
        self.keep_as(ctx, &name, end, pasted)
    }

    /// The same with a file that the Human changed, which has a name for a disk.
    pub fn keep_named(&self, ctx: &egui::Context, name: &str, contents: Vec<u8>) -> PathBuf {
        let (start, end) = match name.rfind('.') {
            Some(at) if at > 0 => name.split_at(at),
            _ => (name, ""),
        };
        self.keep_as(ctx, start, end, Pasted::File(contents))
    }

    fn keep_as(&self, ctx: &egui::Context, name: &str, end: &str, pasted: Pasted) -> PathBuf {
        let mut all = lock(&self.known);
        let mut names = (1..).map(|number: usize| match number {
            1 => self.folder.join(format!("{name}{end}")),
            _ => self.folder.join(format!("{name} {number}{end}")),
        });
        let free = names.find(|path| !all.contains_key(path) && !path.exists());
        let path = free.unwrap_or_else(|| self.folder.join(name));
        all.insert(path.clone(), Known::busy(Instant::now()));
        drop(all);
        let (known, ctx, to) = (self.known.clone(), ctx.clone(), path.clone());
        std::thread::spawn(move || match write(&to, &pasted) {
            Ok(()) => look(&known, &ctx, &to, None),
            Err(_) => note(&known, &ctx, &to, None, Some(Fact::wrong(Problem::NotKept))),
        });
        path
    }

    /// It is in no message any more. Only what was pasted is deleted.
    pub fn drop_file(&self, path: &Path) {
        lock(&self.known).remove(path);
        if path.parent() == Some(self.folder.as_path()) {
            let _ = fs::remove_file(path);
        }
    }
}

impl Known {
    fn busy(now: Instant) -> Self {
        Self {
            fact: None,
            stamp: None,
            looked: now,
            shown: now,
            is_busy: true,
        }
    }
}

/// `fact` is `None` if nothing changed.
fn note(known: &Mutex<All>, ctx: &egui::Context, path: &Path, stamp: Stamp, fact: Option<Fact>) {
    let mut all = lock(known);
    // It may have been taken out of the message meanwhile.
    let Some(known) = all.get_mut(path) else {
        return;
    };
    (known.is_busy, known.looked) = (false, Instant::now());
    if let Some(fact) = fact {
        (known.fact, known.stamp) = (Some(fact), stamp);
        ctx.request_repaint();
    }
}

fn look(known: &Mutex<All>, ctx: &egui::Context, path: &Path, before: Stamp) {
    let about = fs::metadata(path);
    let stamp = about.as_ref().ok();
    let stamp = stamp.map(|about| (about.len(), about.modified().ok()));
    if stamp.is_some() && stamp == before {
        note(known, ctx, path, stamp, None);
        return;
    }
    let fact = match about {
        Ok(about) => examine(ctx, path, &about),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            Fact::wrong(Problem::Unreadable)
        }
        Err(_) => Fact::wrong(Problem::Gone),
    };
    note(known, ctx, path, stamp, Some(fact));
}

fn examine(ctx: &egui::Context, path: &Path, about: &fs::Metadata) -> Fact {
    if about.is_dir() {
        return match fs::read_dir(path) {
            Ok(_) => Fact {
                kind: Kind::Folder,
                size: 0,
                problem: None,
            },
            Err(_) => Fact::wrong(Problem::Unreadable),
        };
    }
    // To open a pipe would wait for its other end.
    if !about.is_file() {
        return Fact::wrong(Problem::NoFile);
    }
    let Ok(mut file) = File::open(path) else {
        return Fact::wrong(Problem::Unreadable);
    };
    let size = about.len();
    let end = path.extension().unwrap_or_default().to_string_lossy();
    let kind = if PICTURES.contains(&end.to_lowercase().as_str()) {
        Kind::Picture((size <= MAX_PICTURE).then(|| copies(ctx, path)).flatten())
    } else {
        match read_text(&mut file) {
            Some(text) if !text.is_empty() => {
                Kind::Text((size <= MAX_READ).then(|| text.lines().count()))
            }
            _ => Kind::Other,
        }
    };
    Fact {
        kind,
        size,
        problem: (size == 0).then_some(Problem::Empty),
    }
}

/// The start of a file, if it is a text.
fn read_text(file: &mut impl Read) -> Option<String> {
    let mut start = Vec::new();
    file.take(MAX_READ).read_to_end(&mut start).ok()?;
    if start.contains(&0) {
        return None;
    }
    match String::from_utf8(start) {
        Ok(text) => Some(text),
        // Its end can be in the middle of a letter.
        Err(error) => {
            let valid = error.utf8_error().valid_up_to();
            let mut start = error.into_bytes();
            (start.len() as u64 == MAX_READ && start.len() - valid < 4).then(|| {
                start.truncate(valid);
                String::from_utf8(start).unwrap_or_default()
            })
        }
    }
}

fn copies(ctx: &egui::Context, path: &Path) -> Option<Copies> {
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(MAX_SIDE), Some(MAX_SIDE));
    limits.max_alloc = Some(MAX_MEMORY);
    reader.limits(limits);
    let picture = reader.decode().ok()?.to_rgba8();
    let size = [picture.width(), picture.height()];
    let texture = |side: u32| {
        let longer = size[0].max(size[1]).max(side);
        let of = |one: u32| (u64::from(one) * u64::from(side) / u64::from(longer)).max(1) as u32;
        let copy = match longer == side {
            true => picture.clone(),
            false => imageops::thumbnail(&picture, of(size[0]), of(size[1])),
        };
        let sides = [copy.width() as usize, copy.height() as usize];
        let pixels = ColorImage::from_rgba_unmultiplied(sides, &copy);
        ctx.load_texture("given", pixels, TextureOptions::LINEAR)
    };
    Some(Copies {
        size,
        small: texture(SMALL),
    })
}

#[cfg(test)]
mod tests;
