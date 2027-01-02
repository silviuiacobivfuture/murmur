//! Gets what is in a file. Nothing here blocks a frame, and the contents of files that
//! somebody else chose are never read in this process: `murmur-view` does that in one of
//! its own, and the daemon makes the copies of pictures.

use std::{
    fs::{self, File},
    io::{Cursor, Read as _},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use image::{DynamicImage, ImageDecoder as _, ImageReader, Limits, RgbaImage};
use murmur_proto::{Attachment, Failure, Reply, Request};
use murmur_view::{Content, Kind, MAX_FILE, View, ViewError, Viewer};

use super::words;

/// The longer side of a copy. The daemon gives what it can.
const SIDE: u16 = 4096;
const MAX_SIDE: u32 = 20_000;
const MAX_MEMORY: u64 = 512 * 1024 * 1024;
/// A program may still play what was given to it.
const LEFT: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Debug)]
pub enum Source {
    /// Part of a message, or on the shared clipboard.
    Sent(Attachment),
    /// The Human's own, which is not sent yet.
    Own(PathBuf),
}

impl Source {
    pub fn name(&self) -> String {
        match self {
            Self::Sent(file) => file.name.clone(),
            Self::Own(path) => {
                let name = path.file_name().unwrap_or(path.as_os_str());
                name.to_string_lossy().into_owned()
            }
        }
    }

    pub fn is_own(&self) -> bool {
        matches!(self, Self::Own(_))
    }

    pub fn size(&self) -> u64 {
        match self {
            Self::Sent(file) => file.size,
            Self::Own(path) => fs::metadata(path).map_or(0, |about| about.len()),
        }
    }
}

/// A folder of the window alone, which goes with its last user.
pub struct Private {
    folder: PathBuf,
    is_kept: bool,
}

impl Private {
    /// Within `folder`, which is the window's own too.
    pub fn new(folder: &Path, is_kept: bool) -> std::io::Result<Self> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        make(folder, true)?;
        loop {
            let count = COUNT.fetch_add(1, Ordering::Relaxed);
            let inside = folder.join(format!("{}-{count}", std::process::id()));
            match make(&inside, false) {
                Ok(()) => {
                    return Ok(Self {
                        folder: inside,
                        is_kept,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        if !self.is_kept {
            // What cannot be removed goes when the window opens the next time.
            let _ = fs::remove_dir_all(&self.folder);
        }
    }
}

fn make(folder: &Path, is_recursive: bool) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(is_recursive);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// Where files are while they are looked at, beside the settings of the window.
pub fn folder(preferences: Option<&Path>) -> PathBuf {
    let own = || std::env::temp_dir().join(format!("murmur-viewed-{}", std::process::id()));
    preferences.map_or_else(own, |path| path.with_file_name("viewed"))
}

/// Removes what a crash left, and what was given to other programs long ago.
pub fn clean(folder: PathBuf) {
    std::thread::spawn(move || {
        for inside in fs::read_dir(folder).into_iter().flatten().flatten() {
            let changed = inside.metadata().and_then(|about| about.modified());
            let age = changed.ok().and_then(|at| at.elapsed().ok());
            if age.is_some_and(|age| age > LEFT) {
                let _ = fs::remove_dir_all(inside.path());
            }
        }
    });
}

/// What a file turned out to be.
pub enum Seen {
    Empty,
    Folder,
    /// Whether it is a video.
    Played(bool),
    Picture(Arc<RgbaImage>),
    /// With the file itself, which pages are drawn from later.
    View(View, PathBuf, Option<Arc<Private>>),
}

/// What to do to see a file.
#[allow(clippy::large_enum_variant)] // One for each open viewer.
pub enum First {
    Done(Seen),
    Ask(Request),
    Save,
    /// It is here, and has to be read beside the frame.
    Read(PathBuf),
}

pub fn first(source: &Source) -> Result<First, ViewError> {
    let Source::Sent(file) = source else {
        let Source::Own(path) = source else {
            return Err(ViewError::Unreadable);
        };
        return Ok(First::Read(path.clone()));
    };
    if file.size == 0 {
        return Ok(First::Done(Seen::Empty));
    }
    if let Some(is_video) = words::played(&file.name) {
        return Ok(First::Done(Seen::Played(is_video)));
    }
    // Nothing is asked for a file that is refused, since the daemon would copy it first.
    if file.size > MAX_FILE {
        return Err(ViewError::TooLarge);
    }
    let kind = file.media_type.as_str();
    match kind.starts_with("image/") && !kind.starts_with("image/svg") {
        true => Ok(First::Ask(preview(file))),
        false => Ok(First::Save),
    }
}

pub fn preview(file: &Attachment) -> Request {
    Request::Preview {
        hash: file.hash,
        side: SIDE,
    }
}

pub fn save(file: &Attachment, folder: &Path) -> Request {
    Request::SaveFile {
        hash: file.hash,
        folder: folder.to_owned(),
        packed: true,
    }
}

/// The path of a file that the daemon wrote, if it is where it was asked for.
pub fn saved(reply: Reply, folder: &Path) -> Option<PathBuf> {
    match reply {
        Reply::Saved { path } if path.parent() == Some(folder) => Some(path),
        _ => None,
    }
}

fn io_error(error: &std::io::Error) -> ViewError {
    ViewError::Io(error.to_string())
}

/// Looks into a file of this machine.
pub fn read(path: PathBuf, private: Option<Arc<Private>>) -> Result<Seen, ViewError> {
    let about = fs::metadata(&path).map_err(|error| io_error(&error))?;
    if about.is_dir() {
        return Ok(Seen::Folder);
    }
    // To open a pipe would wait for its other end.
    if !about.is_file() {
        return Err(ViewError::Unreadable);
    }
    if about.len() == 0 {
        return Ok(Seen::Empty);
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if let Some(is_video) = words::played(&name) {
        return Ok(Seen::Played(is_video));
    }
    if about.len() > MAX_FILE {
        return Err(ViewError::TooLarge);
    }
    // The Human's own pictures are read here, as their small copies are.
    if private.is_none() && kind(&path)? == Kind::Picture {
        let contents = fs::read(&path).map_err(|error| io_error(&error))?;
        return Ok(Seen::Picture(Arc::new(picture(&contents)?)));
    }
    let view = Viewer::own()?.view(&path)?;
    Ok(Seen::View(view, path, private))
}

fn kind(path: &Path) -> Result<Kind, ViewError> {
    let mut head = Vec::new();
    let file = File::open(path).map_err(|error| io_error(&error))?;
    let read = file.take(8192).read_to_end(&mut head);
    read.map_err(|error| io_error(&error))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Ok(murmur_view::kind(&name, &head))
}

/// Whether both its name and its contents are of a kind that a player opens, and nothing
/// that could be run.
pub fn is_playable(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let is_played = matches!(kind(path), Ok(Kind::Sound | Kind::Video));
    is_played && words::played(&name).is_some()
}

/// One page of a PDF, which another process draws.
pub fn page(path: &Path, number: usize, width: u32) -> Result<RgbaImage, ViewError> {
    picture(&Viewer::own()?.page(path, number, width)?)
}

/// The copy that the daemon made of a picture.
pub fn copy(reply: Reply) -> Result<Seen, ViewError> {
    let Reply::Preview {
        picture: Some(made),
    } = reply
    else {
        return Err(ViewError::Unreadable);
    };
    let contents = BASE64_STANDARD.decode(made.data);
    let contents = contents.map_err(|_| ViewError::Unreadable)?;
    Ok(Seen::Picture(Arc::new(picture(&contents)?)))
}

fn picture(contents: &[u8]) -> Result<RgbaImage, ViewError> {
    decode(contents).ok_or(ViewError::Unreadable)
}

fn decode(contents: &[u8]) -> Option<RgbaImage> {
    let reader = ImageReader::new(Cursor::new(contents));
    let mut reader = reader.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(MAX_SIDE), Some(MAX_SIDE));
    limits.max_alloc = Some(MAX_MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    // Phones store photos as the sensor saw them.
    let turned = decoder.orientation().ok();
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(turned) = turned {
        picture.apply_orientation(turned);
    }
    Some(picture.to_rgba8())
}

pub fn failure(error: &ViewError) -> Failure {
    Failure::from(error)
}

/// It is a picture after all, although its type said nothing of that.
pub fn is_picture(seen: &Seen) -> bool {
    matches!(seen, Seen::View(view, ..) if view.content == Content::Picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(name: &str, media_type: &str, size: u64) -> Source {
        Source::Sent(Attachment {
            hash: [7; 32],
            size,
            name: name.into(),
            media_type: media_type.into(),
        })
    }

    #[test]
    fn a_large_or_harmful_file_is_never_asked_for() {
        let way = |name, kind, size| first(&sent(name, kind, size));
        assert!(matches!(
            way("a.txt", "text/plain", 0),
            Ok(First::Done(Seen::Empty))
        ));
        assert!(matches!(
            way("a.txt", "text/plain", MAX_FILE + 1),
            Err(ViewError::TooLarge)
        ));
        assert!(matches!(
            way("a.mp4", "video/mp4", MAX_FILE + 1),
            Ok(First::Done(Seen::Played(true)))
        ));
        // Its type says that it is a sound, and a click would start a program.
        assert!(matches!(way("a.desktop", "audio/mpeg", 9), Ok(First::Save)));
        assert!(matches!(way("a.png", "image/png", 9), Ok(First::Ask(_))));
        assert!(matches!(way("a.svg", "image/svg+xml", 9), Ok(First::Save)));
    }

    #[test]
    fn what_was_looked_at_is_gone_afterwards() {
        let folder = tempfile::tempdir().unwrap();
        let viewed = folder.path().join("viewed");
        let one = Private::new(&viewed, false).unwrap();
        let other = Private::new(&viewed, true).unwrap();
        let (gone, kept) = (one.folder().to_owned(), other.folder().to_owned());
        fs::write(gone.join("a.txt"), "a").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&gone).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        drop((one, other));
        assert!(!gone.exists() && kept.exists());
        let path = viewed.join("else.txt");
        assert_eq!(saved(Reply::Saved { path }, &kept), None);
    }

    #[test]
    fn only_what_a_player_knows_is_given_to_one() {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str, contents: &[u8]| {
            let path = folder.path().join(name);
            fs::write(&path, contents).unwrap();
            path
        };
        assert!(is_playable(&file("a.mp3", b"ID3\x04\0\0\0\0\0\0")));
        assert!(!is_playable(&file("b.mp3", b"[Desktop Entry]\nExec=x\n")));
        assert!(!is_playable(&file("a.desktop", b"ID3\x04\0\0\0\0\0\0")));
    }
}
