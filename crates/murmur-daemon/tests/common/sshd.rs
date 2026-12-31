//! A real SSH server for one machine of a test: its own port, keys and settings, and
//! no right to anything of the computer. It reads keys only from the home folder that
//! the daemon has in tests, never from the real one.

use std::{
    fs,
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    time::Duration,
};

use tempfile::TempDir;

use super::Machine;

pub struct Sshd {
    pub port: u16,
    pub folder: TempDir,
    process: Child,
}

/// Where the daemon of a test puts keys.
pub fn keys_file(machine: &Machine) -> PathBuf {
    let home = machine.folder.path().join("data/home");
    home.join(".ssh/authorized_keys")
}

pub fn make_key(path: &Path) -> String {
    let mut keygen = Command::new("ssh-keygen");
    keygen.args(["-q", "-t", "ed25519", "-N", "", "-C", "test", "-f"]);
    assert!(keygen.arg(path).status().unwrap().success());
    let public = fs::read_to_string(path.with_extension("pub")).unwrap();
    public.trim().trim_end_matches(" test").to_owned()
}

impl Sshd {
    pub fn start(machine: &Machine) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = port.local_addr().unwrap().port();
        let host = folder.path().join("host");
        make_key(&host);
        // The folders of tests are below one that everybody can write to.
        let settings = format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\n\
             StrictModes no\nUsePAM no\nPasswordAuthentication no\n\
             KbdInteractiveAuthentication no\nPidFile none\nLogLevel VERBOSE\n",
            host.display(),
            keys_file(machine).display(),
        );
        let config = folder.path().join("sshd_config");
        fs::write(&config, settings).unwrap();
        let log = fs::File::create(folder.path().join("log")).unwrap();
        // It starts itself again for each login, by its full path.
        let program = ["/usr/sbin/sshd", "/usr/bin/sshd"];
        let program = program.iter().find(|path| Path::new(path).exists());
        let process = Command::new(program.expect("the OpenSSH server is needed"))
            .args(["-D", "-e", "-f"])
            .arg(&config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .unwrap();
        for _ in 0..3000 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Self {
            port,
            folder,
            process,
        }
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.folder.path().join("log")).unwrap()
    }

    /// Uses a key as somebody would who has it, with `more` options of `ssh`.
    pub fn login(&self, key: &Path, more: &[&str], command: &str) -> Output {
        Command::new("ssh")
            .args([
                "-F",
                "none",
                "-o",
                "BatchMode=yes",
                "-o",
                "IdentitiesOnly=yes",
            ])
            .args([
                "-o",
                "StrictHostKeyChecking=no",
                "-o",
                "UserKnownHostsFile=/dev/null",
            ])
            .args(["-o", "LogLevel=ERROR", "-p", &self.port.to_string(), "-i"])
            .arg(key)
            .args(more)
            .args(["127.0.0.1", command])
            .env_remove("SSH_AUTH_SOCK")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
