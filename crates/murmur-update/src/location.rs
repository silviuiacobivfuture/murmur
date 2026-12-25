//! Finds the program to replace, and refuses places that are not ours.

use std::path::{Path, PathBuf};

use crate::UpdateError;

/// The previous version is kept under the program's name with this ending.
pub(crate) const PREVIOUS: &str = ".previous";

/// Resolves links, so that the program itself is replaced and not a link to it.
/// Running the kept previous version updates the program it stands in for.
pub(crate) fn resolve(program: &Path) -> Result<PathBuf, UpdateError> {
    let failed = |error| UpdateError::file(program, &error);
    let is_link = program
        .symlink_metadata()
        .is_ok_and(|data| data.is_symlink());
    let path = if is_link {
        program.canonicalize().map_err(failed)?
    } else {
        std::path::absolute(program).map_err(failed)?
    };
    // A long path form on Windows, so only used where it changes nothing else.
    let path = match (cfg!(windows), path.parent(), path.file_name()) {
        (false, Some(folder), Some(name)) => folder.canonicalize().map_err(failed)?.join(name),
        _ => path,
    };
    let name = path.file_name().and_then(|name| name.to_str());
    match name.and_then(|name| name.strip_suffix(PREVIOUS)) {
        Some(stem) => Ok(path.with_file_name(format!("{stem}{}", std::env::consts::EXE_SUFFIX))),
        None => Ok(path),
    }
}

pub(crate) fn previous(program: &Path) -> PathBuf {
    let stem = program.file_stem().unwrap_or_default().to_string_lossy();
    program.with_file_name(format!("{stem}{PREVIOUS}"))
}

/// The program and the version before it, if murmur itself installed them.
pub fn installed_files(program: &Path) -> Result<[PathBuf; 2], UpdateError> {
    let program = resolve(program)?;
    check(&program)?;
    Ok([previous(&program), program])
}

/// Path pieces that belong to a package manager, its name and what to do.
const MANAGERS: [(&str, &str, &str); 16] = [
    ("/cellar/", "Homebrew", "brew upgrade murmur"),
    (
        "/nix/store/",
        "Nix",
        "update it in your Nix configuration or profile",
    ),
    ("/gnu/store/", "Guix", "guix upgrade murmur"),
    ("/snap/", "Snap", "snap refresh murmur"),
    ("/flatpak/", "Flatpak", "flatpak update"),
    (
        "/.cargo/bin/",
        "cargo",
        "repeat the `cargo install` command that installed it",
    ),
    ("/mise/installs/", "mise", "mise upgrade murmur"),
    (
        "/.asdf/installs/",
        "asdf",
        "install the new version with asdf",
    ),
    ("/scoop/apps/", "Scoop", "scoop update murmur"),
    ("/chocolatey/", "Chocolatey", "choco upgrade murmur"),
    ("/winget/packages/", "WinGet", "winget upgrade murmur"),
    (
        "/windowsapps/",
        "the Microsoft Store",
        "update it in the Microsoft Store",
    ),
    (
        "/node_modules/",
        "npm",
        "update the package that contains it",
    ),
    ("/usr/bin/", SYSTEM, SYSTEM_FIX),
    ("/usr/sbin/", SYSTEM, SYSTEM_FIX),
    ("/usr/lib/", SYSTEM, SYSTEM_FIX),
];
const SYSTEM: &str = "the system's package manager";
const SYSTEM_FIX: &str = "update it with the system's package manager, such as apt, dnf or pacman";

pub(crate) fn check(program: &Path) -> Result<(), UpdateError> {
    let text = program.to_string_lossy().replace('\\', "/").to_lowercase();
    for (piece, manager, fix) in MANAGERS {
        // System folders only count at the start: a home may contain usr/bin.
        let found = if manager == SYSTEM {
            text.starts_with(piece) || text.starts_with(piece.trim_start_matches("/usr"))
        } else {
            text.contains(piece)
        };
        if found {
            return Err(UpdateError::Managed {
                program: program.to_path_buf(),
                manager,
                fix,
            });
        }
    }
    // Cargo leaves these in every target folder and every profile's folder.
    let built = program.ancestors().skip(1).any(|folder| {
        folder.join(".rustc_info.json").exists() || folder.join(".cargo-lock").exists()
    });
    if built {
        return Err(UpdateError::BuildFolder(program.to_path_buf()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_managers_keep_their_files() {
        for (path, name) in [
            ("/usr/bin/murmur", SYSTEM),
            ("/bin/murmur", SYSTEM),
            ("/opt/homebrew/Cellar/murmur/0.1.0/bin/murmur", "Homebrew"),
            ("/nix/store/abc-murmur/bin/murmur", "Nix"),
            ("/home/a/.cargo/bin/murmur", "cargo"),
            (r"C:\Users\a\scoop\apps\murmur\current\murmur.exe", "Scoop"),
        ] {
            match check(Path::new(path)) {
                Err(UpdateError::Managed { manager, .. }) => assert_eq!(manager, name),
                other => panic!("{path}: {other:?}"),
            }
        }
        for path in [
            "/home/a/.local/bin/murmur",
            "/usr/local/bin/murmur",
            "/home/a/usr/bin/murmur",
            "/home/a/target/murmur",
        ] {
            assert_eq!(check(Path::new(path)), Ok(()), "{path}");
        }
    }

    #[test]
    fn a_cargo_build_is_refused() {
        let program = std::env::current_exe().unwrap();
        assert!(matches!(check(&program), Err(UpdateError::BuildFolder(_))));
    }

    #[cfg(unix)]
    #[test]
    fn links_and_the_previous_version_lead_to_the_program() {
        use std::fs;

        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let program = root.join("murmur");
        fs::write(&program, "x").unwrap();
        let link = root.join("link");
        std::os::unix::fs::symlink(&program, &link).unwrap();
        assert_eq!(resolve(&link), Ok(program.clone()));
        assert_eq!(resolve(&previous(&program)), Ok(program.clone()));
        fs::remove_file(&program).unwrap();
        assert_eq!(resolve(&program), Ok(program));
    }
}
