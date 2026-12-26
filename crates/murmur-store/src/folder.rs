//! Folders travel as one file, a plain tar archive. So a transfer continues where
//! it stopped, and any other program can open one too.
//!
//! What is inside may come from another Human. Nothing is written outside the
//! new folder: entries cannot lead out of it, and links are made last, so that
//! no file is ever written through one.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

use tar::{Archive, Builder, EntryType, Header};

use crate::{
    Blobs, Hash, StoreError,
    blobs::{hex, random},
    file_name::{portable, unused_folder, unused_path},
};

/// Folders within folders. More is a loop or an attack.
const MAX_DEPTH: usize = 128;

/// What was stored of a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packed {
    pub hash: Hash,
    /// Of the archive.
    pub size: u64,
    /// Links that lead out of the folder, and things that are no files.
    pub left_out: u64,
}

enum Kind {
    Folder,
    File(u64),
    Link(PathBuf),
}

struct Found {
    path: PathBuf,
    /// From the folder itself, with `/`.
    name: String,
    kind: Kind,
}

/// The bytes in a folder, without following links.
pub fn folder_size(folder: &Path) -> io::Result<u64> {
    let mut size = 0;
    walk(folder, &mut |found| {
        if let Kind::File(length) = found.kind {
            size += length;
        }
        Ok(())
    })?;
    Ok(size)
}

/// Calls `each` for everything in a folder, in order of names, so that the same
/// folder always makes the same archive. Returns how much was left out.
fn walk(folder: &Path, each: &mut impl FnMut(Found) -> io::Result<()>) -> io::Result<u64> {
    let mut left_out = 0;
    let mut open = vec![(folder.to_owned(), String::new(), 0)];
    while let Some((folder, inside, depth)) = open.pop() {
        let mut entries: Vec<_> = fs::read_dir(&folder)
            .and_then(Iterator::collect)
            .map_err(|error| about(&folder, &error))?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let name = format!("{inside}{}", entry.file_name().to_string_lossy());
            let data = fs::symlink_metadata(&path).map_err(|error| about(&path, &error))?;
            let kind = if data.is_dir() {
                if depth == MAX_DEPTH {
                    return Err(io::Error::other("there are too many folders in each other"));
                }
                open.push((path.clone(), format!("{name}/"), depth + 1));
                Kind::Folder
            } else if data.is_file() {
                Kind::File(data.len())
            } else {
                match fs::read_link(&path) {
                    Ok(target) if stays_inside(&target, depth) => Kind::Link(target),
                    _ => {
                        left_out += 1;
                        continue;
                    }
                }
            };
            each(Found { path, name, kind })?;
        }
    }
    Ok(left_out)
}

/// Names what could not be read, which the system's own message does not.
fn about(path: &Path, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// Whether a link in a folder at this depth leads to something in the same
/// folder. It may only go up at its start. Later, `..` could follow another link
/// and end up anywhere.
fn stays_inside(target: &Path, depth: usize) -> bool {
    use std::path::Component;
    let mut parts = target.components().peekable();
    let mut ups = 0;
    while parts.next_if_eq(&Component::ParentDir).is_some() {
        ups += 1;
    }
    ups <= depth && parts.all(|part| matches!(part, Component::Normal(_)))
}

/// Fails if a file became shorter. The archive would be broken.
struct Exactly {
    file: File,
    left: u64,
}

impl Read for Exactly {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let most = self.left.min(buffer.len() as u64) as usize;
        let read = self.file.read(&mut buffer[..most])?;
        if read == 0 && most > 0 {
            return Err(io::Error::other("a file changed while it was being read"));
        }
        self.left -= read as u64;
        Ok(read)
    }
}

/// The contents of a stored file, one after the other.
struct Flow<'a> {
    reader: crate::Reader<'a>,
    chunk: Vec<u8>,
    used: usize,
}

impl Read for Flow<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.used == self.chunk.len() {
            let next = self.reader.next_chunk();
            let next = next.map_err(|error| io::Error::other(error.to_string()))?;
            self.chunk = next.unwrap_or_default();
            self.used = 0;
        }
        let read = (&self.chunk[self.used..]).read(buffer)?;
        self.used += read;
        Ok(read)
    }
}

impl Blobs {
    fn flow(&self, hash: &Hash) -> Result<Flow<'_>, StoreError> {
        Ok(Flow {
            reader: self.read(hash)?,
            chunk: Vec::new(),
            used: 0,
        })
    }

    /// Stores one of these files in another place as well.
    pub fn copy_to(&self, other: &Self, hash: &Hash) -> Result<(), StoreError> {
        if other.contains(hash) {
            return Ok(());
        }
        other.import(self.flow(hash)?).map(|_| ())
    }

    /// Stores a folder with everything in it.
    pub fn import_folder(&self, folder: &Path) -> Result<Packed, StoreError> {
        let mut left_out = 0;
        let (hash, size) = self.import_with(|writer| {
            let mut archive = Builder::new(writer);
            left_out = walk(folder, &mut |found| pack(&mut archive, &found))?;
            archive.finish()
        })?;
        Ok(Packed {
            hash,
            size,
            left_out,
        })
    }

    /// Unpacks a stored folder into `folder` under a safe form of `name`. It gets
    /// that name only once it is complete.
    pub fn export_folder(
        &self,
        hash: &Hash,
        folder: &Path,
        name: &str,
    ) -> Result<PathBuf, StoreError> {
        let mut reader = self.flow(hash)?;
        let unfinished = folder.join(format!(".murmur-{}.part", hex(&random::<8>()?)));
        fs::create_dir(&unfinished)?;
        let unpacked = unpack(&mut reader, &unfinished).and_then(|()| {
            let path = unused_folder(folder, name)?;
            // Windows does not put it in place of the empty one.
            fs::remove_dir(&path)?;
            fs::rename(&unfinished, &path)?;
            Ok(path)
        });
        if unpacked.is_err() {
            let _ = fs::remove_dir_all(&unfinished);
        }
        unpacked
    }
}

fn pack(archive: &mut Builder<impl io::Write>, found: &Found) -> io::Result<()> {
    let data = fs::symlink_metadata(&found.path)?;
    let mut header = Header::new_gnu();
    let changed = data.modified().ok();
    let changed = changed.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    header.set_mtime(changed.map_or(0, |time| time.as_secs()));
    header.set_mode(if is_program(&data) { 0o755 } else { 0o644 });
    header.set_size(0);
    match &found.kind {
        Kind::Folder => {
            header.set_entry_type(EntryType::Directory);
            header.set_mode(0o755);
            archive.append_data(&mut header, format!("{}/", found.name), io::empty())
        }
        Kind::File(size) => {
            header.set_entry_type(EntryType::Regular);
            header.set_size(*size);
            let file = File::open(&found.path).map_err(|error| about(&found.path, &error))?;
            let content = Exactly { file, left: *size };
            archive.append_data(&mut header, &found.name, content)
        }
        Kind::Link(target) => {
            header.set_entry_type(EntryType::Symlink);
            archive.append_link(&mut header, &found.name, target)
        }
    }
}

#[cfg(unix)]
fn is_program(data: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    data.is_file() && data.permissions().mode() & 0o100 != 0
}

#[cfg(not(unix))]
fn is_program(_: &fs::Metadata) -> bool {
    false
}

fn unpack(source: &mut impl Read, folder: &Path) -> Result<(), StoreError> {
    let mut archive = Archive::new(source);
    let mut links = Vec::new();
    for entry in archive.entries().map_err(broken)? {
        let mut entry = entry.map_err(broken)?;
        let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let Some((path, depth)) = place(folder, &name) else {
            return Err(StoreError::Damaged(
                "a folder has an impossible name in it".into(),
            ));
        };
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            fs::create_dir_all(&path)?;
        } else if kind.is_file() {
            write(&mut entry, &path)?;
        } else if kind.is_symlink()
            && let Some(target) = entry.link_name().map_err(broken)?
        {
            links.push((path, target.into_owned(), depth));
        }
        // Anything else is never packed, such as devices.
    }
    for (path, target, depth) in links {
        if stays_inside(&target, depth) && is_plain(folder, &path) {
            link(&target, &path)?;
        }
    }
    Ok(())
}

fn broken(error: io::Error) -> StoreError {
    StoreError::Damaged(format!("a folder could not be unpacked: {error}"))
}

/// Where an entry goes, and how many folders deep that is.
fn place(folder: &Path, name: &str) -> Option<(PathBuf, usize)> {
    let mut path = folder.to_owned();
    let mut count = 0;
    for part in name.split('/').filter(|part| !matches!(*part, "" | ".")) {
        path.push(portable(part)?);
        count += 1;
    }
    (1..=MAX_DEPTH + 1)
        .contains(&count)
        .then_some((path, count.saturating_sub(1)))
}

fn write(entry: &mut tar::Entry<'_, impl Read>, path: &Path) -> Result<(), StoreError> {
    let parent = path.parent().unwrap_or(path);
    fs::create_dir_all(parent)?;
    // Two names can be the same one on this system. Neither is lost.
    let new = OpenOptions::new().write(true).create_new(true).open(path);
    let mut file = match new {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            unused_path(parent, &name)?.1
        }
        new => new?,
    };
    let size = entry.header().size().map_err(broken)?;
    if io::copy(entry, &mut file)? != size {
        return Err(StoreError::Damaged("a file in a folder was cut off".into()));
    }
    if let Ok(seconds) = entry.header().mtime()
        && let Some(time) = UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
    {
        // Only for the looks of it.
        let _ = file.set_modified(time);
    }
    #[cfg(unix)]
    if entry.header().mode().is_ok_and(|mode| mode & 0o100 != 0) {
        use std::os::unix::fs::PermissionsExt;
        let mode = file.metadata()?.permissions().mode();
        // Whoever may read it may also run it, and nobody gets more than that.
        let mode = mode | ((mode & 0o444) >> 2);
        file.set_permissions(fs::Permissions::from_mode(mode & 0o777))?;
    }
    Ok(())
}

/// Whether only real folders lead to a place that is still free. Another link
/// among them would lead somewhere else.
fn is_plain(folder: &Path, path: &Path) -> bool {
    let mut above = path.ancestors().skip(1).take_while(|one| *one != folder);
    let is_folder = |one: &Path| fs::symlink_metadata(one).is_ok_and(|data| data.is_dir());
    above.all(is_folder) && fs::symlink_metadata(path).is_err()
}

#[cfg(unix)]
fn link(target: &Path, path: &Path) -> Result<(), StoreError> {
    Ok(std::os::unix::fs::symlink(target, path)?)
}

/// Windows lets only administrators make them.
#[cfg(not(unix))]
fn link(_: &Path, _: &Path) -> Result<(), StoreError> {
    Ok(())
}
