//! What goes on while the daemon restarts: updates that another machine or the window
//! asked for, and restarts.

use std::process::{Command as Process, Stdio};

use murmur_client::Client;
use murmur_proto::{Failure, Request};

/// Marks an update that the daemon started, which wants to know its end.
pub const ASKED: &str = "asked";

/// Starts `murmur update` so that it survives the daemon, which it restarts.
pub fn start() -> std::io::Result<()> {
    apart(&["update", &format!("--{ASKED}")])
}

/// Runs this program with `arguments`, so that it survives a restart of the daemon.
pub fn apart(arguments: &[&str]) -> std::io::Result<()> {
    let program = std::env::current_exe()?;
    // systemd ends everything a service started when it restarts the service.
    if std::env::var_os("INVOCATION_ID").is_some() {
        // It starts with systemd's own variables, not with those of the daemon.
        let kept = ["MURMUR_SOCKET", "XDG_DATA_HOME", "PATH"];
        let kept = kept.iter().filter(|name| std::env::var_os(name).is_some());
        let status = Process::new("systemd-run")
            .args(["--user", "--collect", "--quiet"])
            .args(kept.map(|name| format!("--setenv={name}")))
            .arg("--")
            .arg(&program)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if status.is_ok_and(|status| status.success()) {
            return Ok(());
        }
    }
    let mut process = Process::new(program);
    process
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // launchd ends the daemon's process group.
        process.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        const LEAVE_JOB: u32 = 0x0100_0000;
        // The task scheduler ends the daemon's job. Not every job may be left.
        process.creation_flags(NO_WINDOW | LEAVE_JOB);
        if process.spawn().is_ok() {
            return Ok(());
        }
        process.creation_flags(NO_WINDOW);
    }
    let mut child = process.spawn()?;
    // Nobody else would clean up after it if it fails.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Tells the daemon how an update ended that did not replace it.
pub async fn tell(failure: Option<Failure>) {
    if let Ok(mut client) = Client::connect(&murmur_client::default_path()).await {
        let _ = client.request(&Request::UpdateEnded { failure }).await;
    }
}
