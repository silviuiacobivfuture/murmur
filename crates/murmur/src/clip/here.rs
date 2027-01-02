//! `murmur paste --here` and `--save`: saves the files in the folder of the terminal, or in
//! Downloads.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use murmur_proto::{Failure, Pasted};

/// More copies of one name than anybody has.
const MOST: u32 = 10_000;

/// Where browsers put files too.
pub(super) fn downloads() -> Result<PathBuf, Failure> {
    let home = std::env::home_dir().filter(|home| home.is_absolute());
    let nowhere = io::Error::from(io::ErrorKind::NotFound);
    let folder = home.ok_or_else(|| failed(Path::new("Downloads"), &nowhere))?;
    let folder = folder.join("Downloads");
    fs::create_dir_all(&folder).map_err(|error| failed(&folder, &error))?;
    Ok(folder)
}

pub(super) fn current() -> Result<PathBuf, Failure> {
    std::env::current_dir().map_err(|error| failed(Path::new("."), &error))
}

pub(super) fn run(content: &Pasted, folder: &Path) -> Result<(), Failure> {
    let (Pasted::Files(files) | Pasted::Both { files, .. }) = content else {
        return Err(Failure {
            code: "clipboard.no_files".into(),
            message: "there are no files to save here".into(),
            why: "what you copied last is text".into(),
            fix: "run `murmur paste`, then press the keys for paste in a text field".into(),
        });
    };
    for file in files {
        let saved = save(file, folder).map_err(|error| failed(folder, &error))?;
        let name = saved.file_name().unwrap_or_default().to_string_lossy();
        // Names come from other machines.
        let name: String = name.chars().filter(|c| !c.is_control()).collect();
        println!("Saved: {name}");
    }
    Ok(())
}

fn failed(folder: &Path, error: &io::Error) -> Failure {
    Failure {
        code: "clipboard.not_saved".into(),
        message: format!("the files could not be saved in {}", folder.display()),
        why: error.to_string(),
        fix: "check the free space and your permissions for that folder, or use another one".into(),
    }
}

/// Returns its path, with a number if the name was taken. Nothing is ever replaced.
fn save(from: &Path, folder: &Path) -> io::Result<PathBuf> {
    let name = from.file_name().unwrap_or_default().to_string_lossy();
    let is_folder = from.is_dir();
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !is_folder => {
            (stem, format!(".{extension}"))
        }
        _ => (&*name, String::new()),
    };
    for number in 0..MOST {
        let path = folder.join(match number {
            0 => name.clone().into_owned(),
            _ => format!("{stem} ({number}){extension}"),
        });
        let made = match is_folder {
            true => fs::create_dir(&path),
            false => fs::File::create_new(&path).map(drop),
        };
        match made {
            Ok(()) => {
                let copied = match is_folder {
                    true => copy_folder(from, &path),
                    false => fs::copy(from, &path).map(drop),
                };
                if copied.is_err() {
                    // Half a file must not look like a whole one.
                    let _ = match is_folder {
                        true => fs::remove_dir_all(&path),
                        false => fs::remove_file(&path),
                    };
                }
                return copied.map(|()| path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (kind, to) = (entry.file_type()?, to.join(entry.file_name()));
        if kind.is_dir() {
            fs::create_dir(&to)?;
            copy_folder(&entry.path(), &to)?;
        } else if kind.is_symlink() {
            copy_link(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(from)?, to)
}

/// Windows lets only some accounts make links, so what the link names is copied.
#[cfg(not(unix))]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    if from.is_dir() {
        fs::create_dir(to)?;
        return copy_folder(from, to);
    }
    fs::copy(from, to).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_replaced_and_folders_come_whole() {
        let (source, target) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let file = source.path().join("ž plan.txt");
        fs::write(&file, "new").unwrap();
        fs::write(target.path().join("ž plan.txt"), "old").unwrap();
        for expected in ["ž plan (1).txt", "ž plan (2).txt"] {
            let saved = save(&file, target.path()).unwrap();
            assert_eq!(saved, target.path().join(expected));
            assert_eq!(fs::read_to_string(saved).unwrap(), "new");
        }
        let old = fs::read_to_string(target.path().join("ž plan.txt")).unwrap();
        assert_eq!(old, "old");

        let folder = source.path().join("v1.2");
        fs::create_dir_all(folder.join("in/side")).unwrap();
        fs::write(folder.join("in/side/a"), "a").unwrap();
        save(&folder, target.path()).unwrap();
        let second = save(&folder, target.path()).unwrap();
        assert_eq!(second, target.path().join("v1.2 (1)"));
        assert_eq!(fs::read_to_string(second.join("in/side/a")).unwrap(), "a");
    }

    #[test]
    fn a_copy_that_fails_leaves_nothing() {
        let target = tempfile::tempdir().unwrap();
        assert!(save(Path::new("/nowhere/a.txt"), target.path()).is_err());
        assert_eq!(fs::read_dir(target.path()).unwrap().count(), 0);
    }
}
