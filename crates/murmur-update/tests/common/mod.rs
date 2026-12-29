//! A fake release site, its signing key and an installed murmur, all in one
//! temporary folder. The programs are shell scripts.
#![allow(dead_code)]

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use flate2::{Compression, write::GzEncoder};
use minisign::{KeyAlgorithm, KeyPair};
use murmur_update::{Source, Updater, Version, target};

pub struct World {
    folder: tempfile::TempDir,
    pub keys: KeyPair,
}

pub fn keys() -> KeyPair {
    KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap()
}

pub fn archive_name() -> String {
    format!("murmur-{}.tar.gz", target().unwrap())
}

fn sha256(bytes: &[u8]) -> String {
    let sum = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, bytes);
    sum.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn archive(program: &str) -> Vec<u8> {
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for (name, data) in [("OFL.txt", "licence"), ("murmur", program)] {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o755);
        let path = format!("murmur-{}/{name}", target().unwrap());
        tar.append_data(&mut header, path, data.as_bytes()).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

impl World {
    /// Murmur 0.2.0 is installed. Nothing is published.
    pub fn new() -> Self {
        let world = Self {
            folder: tempfile::tempdir().unwrap(),
            keys: keys(),
        };
        fs::create_dir(world.path("bin")).unwrap();
        fs::write(world.program(), world.script("0.2.0")).unwrap();
        fs::set_permissions(world.program(), fs::Permissions::from_mode(0o755)).unwrap();
        world
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    pub fn program(&self) -> PathBuf {
        self.path("bin/murmur")
    }

    /// Records that it ran, so tests can tell that a bad download never did.
    pub fn script(&self, version: &str) -> String {
        let log = self.path("ran");
        format!(
            "#!/bin/sh\necho {version} >> '{}'\necho murmur {version}\n",
            log.display()
        )
    }

    pub fn has_run(&self, version: &str) -> bool {
        fs::read_to_string(self.path("ran"))
            .unwrap_or_default()
            .lines()
            .any(|line| line == version)
    }

    pub fn release(&self, version: &str) -> PathBuf {
        self.path(&format!("site/download/v{version}"))
    }

    pub fn publish(&self, version: &str) {
        self.publish_program(version, &self.script(version));
    }

    pub fn publish_program(&self, version: &str, program: &str) {
        let folder = self.release(version);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(archive_name()), archive(program)).unwrap();
        self.sign(version, &self.keys, &format!("murmur v{version}"));
        self.make_latest(version);
    }

    /// Writes the checksums of a release and signs them.
    pub fn sign(&self, version: &str, keys: &KeyPair, comment: &str) {
        let folder = self.release(version);
        let sum = sha256(&fs::read(folder.join(archive_name())).unwrap());
        let sums = format!("{sum}  {}\n{sum}  install.sh\n", archive_name());
        fs::write(folder.join("SHA256SUMS"), &sums).unwrap();
        let signature =
            minisign::sign(None, &keys.sk, sums.as_bytes(), Some(comment), None).unwrap();
        fs::write(folder.join("SHA256SUMS.minisig"), signature.to_string()).unwrap();
    }

    /// As `publish`, with what is new. The signature is over `signed`.
    pub fn publish_notes(&self, version: &str, notes: &str, signed: &str) {
        self.publish(version);
        let folder = self.release(version);
        fs::write(folder.join("NOTES.txt"), notes).unwrap();
        let sums = fs::read_to_string(folder.join("SHA256SUMS")).unwrap();
        let sums = format!("{sums}{}  NOTES.txt\n", sha256(signed.as_bytes()));
        fs::write(folder.join("SHA256SUMS"), &sums).unwrap();
        let comment = format!("murmur v{version}");
        let signature =
            minisign::sign(None, &self.keys.sk, sums.as_bytes(), Some(&comment), None).unwrap();
        fs::write(folder.join("SHA256SUMS.minisig"), signature.to_string()).unwrap();
        self.make_latest(version);
    }

    pub fn make_latest(&self, version: &str) {
        let latest = self.path("site/latest/download");
        fs::create_dir_all(&latest).unwrap();
        for name in ["SHA256SUMS", "SHA256SUMS.minisig", &archive_name()] {
            let _ = fs::copy(self.release(version).join(name), latest.join(name));
        }
    }

    pub fn source(&self) -> Source {
        Source {
            base_url: format!("file://{}", self.path("site").display()),
            public_key: self.keys.pk.to_base64(),
        }
    }

    pub fn updater(&self) -> Updater {
        Updater::new(self.source(), "0.2.0", self.program()).unwrap()
    }

    pub fn updater_at(&self, base_url: String) -> Updater {
        let source = Source {
            base_url,
            ..self.source()
        };
        Updater::new(source, "0.2.0", self.program()).unwrap()
    }

    pub fn installed(&self) -> String {
        run(&self.program())
    }

    pub fn previous(&self) -> Option<String> {
        let path = self.path("bin/murmur.previous");
        path.exists().then(|| run(&path))
    }

    /// Checks that a failure left the program alone and no files behind.
    pub fn assert_untouched(&self) {
        assert_eq!(self.installed(), "0.2.0");
        assert_eq!(self.previous(), None);
        self.assert_tidy();
    }

    pub fn assert_tidy(&self) {
        for entry in fs::read_dir(self.path("bin")).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            let known = ["murmur", "murmur.previous", ".murmur-update.lock"];
            assert!(known.contains(&name.as_str()), "{name} was left behind");
        }
    }
}

/// Reads the version from the script, without the log entry of a real run.
fn run(program: &Path) -> String {
    let text = fs::read_to_string(program).unwrap();
    let mode = fs::metadata(program).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111, "{} cannot run", program.display());
    text.trim().rsplit(' ').next().unwrap().to_owned()
}

/// A service that always works and answers as the installed version.
pub fn healthy(program: &Path, version: &Version) -> Result<(), String> {
    assert_eq!(run(program), version.to_string());
    Ok(())
}

pub struct Reply {
    pub head: String,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn file(path: &Path) -> Self {
        match fs::read(path) {
            Ok(body) => Self {
                head: format!("200 OK\r\nContent-Length: {}", body.len()),
                body,
            },
            Err(_) => Self::status("404 Not Found\r\nContent-Length: 0"),
        }
    }

    pub fn status(head: &str) -> Self {
        Self {
            head: head.into(),
            body: Vec::new(),
        }
    }
}

/// Serves on a free port of this machine until the test ends.
pub fn serve(answer: impl Fn(&str) -> Reply + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let answer = Arc::new(answer);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let answer = Arc::clone(&answer);
            thread::spawn(move || {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let request = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let reply = answer(request.split(' ').nth(1).unwrap());
                let head = format!("HTTP/1.1 {}\r\nConnection: close\r\n\r\n", reply.head);
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&reply.body);
            });
        }
    });
    base
}
