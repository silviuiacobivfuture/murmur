//! What views show but the status does not hold: small pictures, the use of
//! storage, the trusted nets, templates, the projects of Plane and what new rooms
//! begin with. A view only says what it would like to show. It is asked for after
//! the frame, a few at a time.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::{Duration, Instant},
};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use eframe::egui::{
    self, ColorImage, CornerRadius, Image, Response, TextureHandle, TextureOptions, Ui, Vec2, load,
};
use image::imageops;
use murmur_proto::{
    AccountInfo, Attachment, DefaultsAsk, Failure, Nets, PlaneAsk, PlaneProject, Reply, Request,
    RoomAsk, RouteAsk, SoundAsk, SoundReply, SoundState, Storage, TemplateInfo, Tune,
};

use crate::{link::Link, text};

type Hash = [u8; 32];

const AT_ONCE: usize = 4;
const SIDE: u16 = 960;
/// Pixels of the longer side of the smallest copies, for lists.
const TINY: u32 = 72;
/// How many are kept, because each uses up to 4 MB or 20 kB of memory.
const MAX_LARGE: usize = 12;
const MAX_TINY: usize = 400;
/// The machine that has the file may be back by then.
const RETRY: Duration = Duration::from_secs(30);

const OUTDATED: Duration = Duration::from_secs(60);

enum Known {
    Here {
        tiny: TextureHandle,
        large: Option<TextureHandle>,
        used: Cell<Instant>,
    },
    /// Not a picture murmur can show.
    Never,
    Failed(Instant),
}

#[derive(PartialEq, Eq)]
enum Asked {
    Picture(Hash),
    Storage,
    Nets,
    Templates,
    Projects,
    Accounts,
    Defaults,
    Router,
    Sounds,
}

#[derive(Default)]
pub struct Loaded {
    asked: HashMap<u64, Asked>,
    known: HashMap<Hash, Known>,
    wanted: RefCell<Vec<Hash>>,
    /// Files of a room that is not shown, with its ID.
    pub elsewhere: RefCell<HashMap<Hash, String>>,
    storage: Slot<Storage>,
    nets: Slot<Nets>,
    templates: Slot<Vec<TemplateInfo>>,
    projects: Slot<Vec<PlaneProject>>,
    accounts: Slot<Vec<AccountInfo>>,
    defaults: Slot<Defaults>,
    /// Whether the Human always chooses who gets a message.
    router: Slot<(bool, Tune)>,
    sounds: Slot<SoundState>,
}

/// Whether new rooms can begin with a password and a PIN of this machine.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Defaults {
    pub password: bool,
    pub pin: bool,
}

/// Something that is asked for again now and then while it is shown.
struct Slot<T> {
    known: Option<Result<T, Failure>>,
    is_wanted: Cell<bool>,
    at: Option<Instant>,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            known: None,
            is_wanted: Cell::new(false),
            at: None,
        }
    }
}

impl<T> Slot<T> {
    fn get(&self) -> Option<&Result<T, Failure>> {
        if self.at.is_none_or(|at| at.elapsed() > OUTDATED) {
            self.is_wanted.set(true);
        }
        self.known.as_ref()
    }

    /// `None` is an answer to something else.
    fn set(&mut self, result: Result<Option<T>, Failure>) {
        self.at = Some(Instant::now());
        if let Some(known) = result.transpose() {
            self.known = Some(known);
        }
    }
}

impl Loaded {
    /// Shows a file within `room`, once it is here, if it is a picture.
    pub fn file(&self, ui: &mut Ui, file: &Attachment, space: Vec2) -> Option<Response> {
        let is_picture = file.media_type.starts_with("image/");
        is_picture.then(|| self.picture(ui, &file.hash, &file.name, space))?
    }

    pub fn picture(&self, ui: &mut Ui, hash: &Hash, name: &str, space: Vec2) -> Option<Response> {
        let texture = self.texture(hash, space)?;
        let sized = load::SizedTexture::from_handle(texture);
        let scale = (space / sized.size).min_elem().min(1.0);
        let picture = Image::from_texture(sized)
            .fit_to_exact_size(sized.size * scale)
            .corner_radius(CornerRadius::same(4))
            .alt_text(format!("Picture {}", text::one_line(name, 80)));
        Some(ui.add(picture))
    }

    fn texture(&self, hash: &Hash, space: Vec2) -> Option<&TextureHandle> {
        let small = space.max_elem() <= TINY as f32;
        match self.known.get(hash) {
            Some(Known::Here { tiny, large, used }) => {
                used.set(Instant::now());
                if small {
                    return Some(tiny);
                }
                if large.is_none() {
                    self.want(hash);
                }
                large.as_ref()
            }
            Some(Known::Never) => None,
            Some(Known::Failed(at)) if at.elapsed() < RETRY => None,
            _ => {
                self.want(hash);
                None
            }
        }
    }

    fn want(&self, hash: &Hash) {
        let mut wanted = self.wanted.borrow_mut();
        if !wanted.contains(hash) {
            wanted.push(*hash);
        }
    }

    pub fn want_storage(&self) {
        self.storage.is_wanted.set(true);
    }

    /// The use of storage, which is asked for again now and then.
    pub fn storage(&self) -> Option<&Result<Storage, Failure>> {
        self.storage.get()
    }

    pub fn want_nets(&self) {
        self.nets.is_wanted.set(true);
    }

    pub fn nets(&self) -> Option<&Result<Nets, Failure>> {
        self.nets.get()
    }

    pub fn want_templates(&self) {
        self.templates.is_wanted.set(true);
    }

    /// What a room can begin with.
    pub fn templates(&self) -> &[TemplateInfo] {
        match self.templates.get() {
            Some(Ok(templates)) => templates,
            _ => &[],
        }
    }

    /// What the key for Plane opens.
    pub fn projects(&self) -> Option<&Result<Vec<PlaneProject>, Failure>> {
        self.projects.get()
    }

    pub fn want_accounts(&self) {
        self.accounts.is_wanted.set(true);
    }

    /// The accounts in Plane that are connected.
    pub fn accounts(&self) -> Option<&Result<Vec<AccountInfo>, Failure>> {
        self.accounts.get()
    }

    pub fn want_defaults(&self) {
        self.defaults.is_wanted.set(true);
    }

    pub fn defaults(&self) -> Option<&Result<Defaults, Failure>> {
        self.defaults.get()
    }

    pub fn want_router(&self) {
        self.router.is_wanted.set(true);
    }

    pub fn router(&self) -> Option<&Result<(bool, Tune), Failure>> {
        self.router.get()
    }

    pub fn want_sounds(&self) {
        self.sounds.is_wanted.set(true);
    }

    pub fn sounds(&self) -> Option<&Result<SoundState, Failure>> {
        self.sounds.get()
    }

    /// Where a file is, if that is not the room that is shown.
    pub fn room_of(&self, hash: &Hash) -> Option<String> {
        self.elsewhere.borrow().get(hash).cloned()
    }

    /// Called after each frame. What does not fit now is wanted again by the
    /// next one, which every answer causes.
    pub fn ask(&mut self, link: &mut Link) {
        for hash in self.wanted.take() {
            let is_asked = |asked: &Asked| matches!(asked, Asked::Picture(of) if *of == hash);
            if self.asked.len() >= AT_ONCE || self.asked.values().any(is_asked) {
                continue;
            }
            if let Some(id) =
                link.ask_in(self.room_of(&hash), Request::Preview { hash, side: SIDE })
            {
                self.asked.insert(id, Asked::Picture(hash));
            }
        }
        let wanted = [
            (
                self.storage.is_wanted.take(),
                Asked::Storage,
                Request::Storage,
            ),
            (self.nets.is_wanted.take(), Asked::Nets, Request::Nets),
            (
                self.templates.is_wanted.take(),
                Asked::Templates,
                Request::Room(RoomAsk::Templates),
            ),
            (
                self.projects.is_wanted.take(),
                Asked::Projects,
                Request::Plane(PlaneAsk::Projects { account: None }),
            ),
            (
                self.accounts.is_wanted.take(),
                Asked::Accounts,
                Request::Plane(PlaneAsk::Accounts),
            ),
            (
                self.defaults.is_wanted.take(),
                Asked::Defaults,
                Request::Defaults(DefaultsAsk::Show),
            ),
            (
                self.router.is_wanted.take(),
                Asked::Router,
                Request::Route(RouteAsk::Show),
            ),
            (
                self.sounds.is_wanted.take(),
                Asked::Sounds,
                Request::Sounds(SoundAsk::Show),
            ),
        ];
        for (is_wanted, what, request) in wanted {
            if is_wanted
                && !self.asked.values().any(|asked| *asked == what)
                && let Some(id) = link.ask(request)
            {
                self.asked.insert(id, what);
            }
        }
    }

    /// Returns the answer if it belongs to somebody else.
    pub fn answered(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        match self.asked.remove(&id) {
            None => return Some(result),
            Some(Asked::Picture(hash)) => {
                let known = match result {
                    Ok(Reply::Preview { picture }) => picture
                        .and_then(|picture| open(ctx, &picture.data))
                        .unwrap_or(Known::Never),
                    _ => Known::Failed(Instant::now()),
                };
                self.known.insert(hash, known);
                self.forget_old();
            }
            Some(Asked::Storage) => self.storage.set(result.map(|reply| match reply {
                Reply::Storage(storage) => Some(storage),
                _ => None,
            })),
            Some(Asked::Nets) => self.nets.set(result.map(|reply| match reply {
                Reply::Nets(nets) => Some(nets),
                _ => None,
            })),
            Some(Asked::Templates) => self.templates.set(result.map(|reply| match reply {
                Reply::Templates { templates } => Some(templates),
                _ => None,
            })),
            Some(Asked::Projects) => self.projects.set(result.map(|reply| match reply {
                Reply::PlaneProjects { projects } => Some(projects),
                _ => None,
            })),
            Some(Asked::Accounts) => self.accounts.set(result.map(|reply| match reply {
                Reply::PlaneAccounts { accounts } => Some(accounts),
                _ => None,
            })),
            Some(Asked::Router) => self.router.set(result.map(|reply| match reply {
                Reply::Router {
                    always_ask, tune, ..
                } => Some((always_ask, tune)),
                _ => None,
            })),
            Some(Asked::Sounds) => self.sounds.set(result.map(|reply| match reply {
                Reply::Sounds(SoundReply::State(state)) => Some(*state),
                _ => None,
            })),
            Some(Asked::Defaults) => self.defaults.set(result.map(|reply| match reply {
                Reply::Defaults { password, pin } => Some(Defaults { password, pin }),
                _ => None,
            })),
        }
        None
    }

    fn forget_old(&mut self) {
        let used = |known: &Known| match known {
            Known::Here { used, large, .. } => Some((used.get(), large.is_some())),
            _ => None,
        };
        let mut all: Vec<_> = self
            .known
            .iter()
            .filter_map(|(hash, known)| used(known).map(|(at, large)| (at, large, *hash)))
            .collect();
        all.sort_unstable_by_key(|(at, ..)| std::cmp::Reverse(*at));
        for (.., hash) in all.iter().filter(|(_, large, _)| *large).skip(MAX_LARGE) {
            if let Some(Known::Here { large, .. }) = self.known.get_mut(hash) {
                *large = None;
            }
        }
        for (.., hash) in all.iter().skip(MAX_TINY) {
            self.known.remove(hash);
        }
    }
}

/// The daemon made this copy itself, so it is small and harmless.
fn open(ctx: &egui::Context, data: &str) -> Option<Known> {
    let picture = image::load_from_memory(&BASE64_STANDARD.decode(data).ok()?).ok()?;
    let texture = |picture: &image::RgbaImage| {
        let size = [picture.width() as usize, picture.height() as usize];
        let pixels = ColorImage::from_rgba_unmultiplied(size, picture);
        ctx.load_texture("picture", pixels, TextureOptions::LINEAR)
    };
    let picture = picture.to_rgba8();
    let (width, height) = picture.dimensions();
    let longer = width.max(height).max(TINY);
    let tiny = |side: u32| (side * TINY / longer).max(1);
    let tiny = imageops::thumbnail(&picture, tiny(width), tiny(height));
    Some(Known::Here {
        tiny: texture(&tiny),
        large: Some(texture(&picture)),
        used: Cell::new(Instant::now()),
    })
}
