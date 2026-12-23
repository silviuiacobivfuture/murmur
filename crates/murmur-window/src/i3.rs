//! Talks to i3 over its local socket, to find out whether it is running and to
//! focus a window that is already open.

#[cfg(unix)]
pub use unix::{focus, is_running};

/// i3 exists only on X11 systems.
#[cfg(not(unix))]
pub fn is_running() -> bool {
    false
}

#[cfg(not(unix))]
pub fn focus(_class: &str) -> bool {
    false
}

#[cfg(unix)]
mod unix {
    use std::{
        io::{self, Read, Write},
        os::unix::net::UnixStream,
        path::{Path, PathBuf},
        process::{Command, Stdio},
        time::Duration,
    };

    use serde_json::Value;

    const MAGIC: &[u8; 6] = b"i3-ipc";
    const RUN_COMMAND: u32 = 0;
    const GET_TREE: u32 = 4;
    const GET_VERSION: u32 = 7;
    const PATIENCE: Duration = Duration::from_secs(1);
    const MAX_REPLY: u32 = 64 * 1024 * 1024;

    /// True if i3 is managing this desktop. Compatible window managers such as
    /// sway do not count, because the window is made for i3 on X11.
    pub fn is_running() -> bool {
        socket().is_some()
    }

    /// Focuses the window with an X11 class. False if there is none.
    pub fn focus(class: &str) -> bool {
        socket().is_some_and(|path| focus_at(&path, class))
    }

    fn socket() -> Option<PathBuf> {
        let from_environment = std::env::var_os("I3SOCK").map(PathBuf::from);
        // The variable is missing outside i3's own children and stale after i3
        // restarts, so i3 itself is asked too.
        from_environment
            .filter(|path| is_i3(path))
            .or_else(|| ask_i3().filter(|path| is_i3(path)))
    }

    fn ask_i3() -> Option<PathBuf> {
        let output = Command::new("i3")
            .arg("--get-socketpath")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let path = String::from_utf8(output.stdout).ok()?;
        let path = path.trim();
        (output.status.success() && !path.is_empty()).then(|| path.into())
    }

    pub(super) fn is_i3(path: &Path) -> bool {
        call(path, GET_VERSION, "").is_ok_and(|version| {
            version.get("major").is_some()
                && version.get("variant").and_then(Value::as_str) != Some("sway")
        })
    }

    pub(super) fn focus_at(path: &Path, class: &str) -> bool {
        // Looking the window up first means no text is ever put in a command.
        let Some(id) = call(path, GET_TREE, "")
            .ok()
            .and_then(|tree| find(&tree, class))
        else {
            return false;
        };
        call(path, RUN_COMMAND, &format!("[con_id={id}] focus")).is_ok_and(|results| {
            results
                .get(0)
                .and_then(|result| result.get("success"))
                .and_then(Value::as_bool)
                == Some(true)
        })
    }

    fn find(tree: &Value, class: &str) -> Option<u64> {
        let mut waiting = vec![tree];
        while let Some(node) = waiting.pop() {
            let found = node
                .get("window_properties")
                .and_then(|properties| properties.get("class"));
            if found.and_then(Value::as_str) == Some(class) {
                return node.get("id").and_then(Value::as_u64);
            }
            for children in ["nodes", "floating_nodes"] {
                waiting.extend(
                    node.get(children)
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten(),
                );
            }
        }
        None
    }

    fn call(path: &Path, kind: u32, payload: &str) -> io::Result<Value> {
        let mut stream = UnixStream::connect(path)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let length = u32::try_from(payload.len()).map_err(io::Error::other)?;
        let mut message = MAGIC.to_vec();
        message.extend(length.to_ne_bytes());
        message.extend(kind.to_ne_bytes());
        message.extend(payload.as_bytes());
        stream.write_all(&message)?;

        let mut header = [0; 14];
        stream.read_exact(&mut header)?;
        let [.., a, b, c, d, _, _, _, _] = header;
        let length = u32::from_ne_bytes([a, b, c, d]);
        if !header.starts_with(MAGIC) || length > MAX_REPLY {
            return Err(io::Error::other("not an i3 reply"));
        }
        let mut body = Vec::new();
        stream.take(length.into()).read_to_end(&mut body)?;
        serde_json::from_slice(&body).map_err(io::Error::other)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::{
        io::{Read, Write},
        os::unix::net::UnixListener,
        path::{Path, PathBuf},
        sync::mpsc::{Receiver, channel},
    };

    use super::unix::{focus_at, is_i3};

    /// Answers like i3 and reports the commands it was given.
    fn fake(folder: &Path, version: &'static str) -> (PathBuf, Receiver<String>) {
        let path = folder.join("i3.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let (commands, received) = channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut header = [0; 14];
                stream.read_exact(&mut header).unwrap();
                let length = u32::from_ne_bytes(header[6..10].try_into().unwrap());
                let mut body = vec![0; length as usize];
                stream.read_exact(&mut body).unwrap();
                let reply = match header[10] {
                    0 => {
                        commands.send(String::from_utf8(body).unwrap()).unwrap();
                        r#"[{"success":true}]"#
                    }
                    4 => {
                        r#"{"id":1,"nodes":[{"id":2,"window_properties":{"class":"other"}}],
                            "floating_nodes":[{"id":3,"nodes":[
                              {"id":94,"window_properties":{"class":"murmur"}}]}]}"#
                    }
                    _ => version,
                };
                header[6..10].copy_from_slice(&(reply.len() as u32).to_ne_bytes());
                stream.write_all(&header).unwrap();
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        (path, received)
    }

    #[test]
    fn an_open_window_is_focused_wherever_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let (path, commands) = fake(folder.path(), r#"{"major":4}"#);
        assert!(is_i3(&path));
        assert!(focus_at(&path, "murmur"));
        assert_eq!(commands.recv().unwrap(), "[con_id=94] focus");
        assert!(!focus_at(&path, "missing"));
    }

    #[test]
    fn sway_and_dead_sockets_are_not_i3() {
        let folder = tempfile::tempdir().unwrap();
        let (path, _commands) = fake(folder.path(), r#"{"major":1,"variant":"sway"}"#);
        assert!(!is_i3(&path));
        assert!(!is_i3(&folder.path().join("nothing.sock")));
    }
}
