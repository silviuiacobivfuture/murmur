//! Tests of what only the Human can do. Whoever builds murmur may run them in a Claude,
//! and then murmur rightly takes everything below it for an agent.

/// Runs its arguments. Their parent is gone, and their session has nothing of the one
/// before.
#[cfg(unix)]
pub const APART: &str = r#"
import os, subprocess, sys
get, give = os.pipe()
if os.fork():
    os.close(give)
    sys.exit(int(os.read(get, 9) or b"1"))
os.setsid()
if os.fork():
    os._exit(0)
code = subprocess.run(sys.argv[1:]).returncode
os.write(give, str(1 if code else 0).encode())
"#;

/// Runs the test of this thread outside of that Claude, if there is one. `false` if it
/// ran there, so nothing is left to do.
#[cfg(unix)]
pub fn is_outside() -> bool {
    if std::env::var_os("CLAUDECODE").is_none() {
        return true;
    }
    let thread = std::thread::current();
    // murmur also looks at what the processes above it were started with.
    let variables = std::env::vars_os().filter(|(name, _)| {
        let name = name.to_string_lossy();
        !name.contains("CLAUDE")
    });
    let test = std::process::Command::new("python3")
        .env_clear()
        .envs(variables)
        .args(["-c", APART])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", thread.name().unwrap(), "--nocapture"])
        .status();
    assert!(test.unwrap().success(), "it failed outside of Claude");
    false
}

#[cfg(not(unix))]
pub fn is_outside() -> bool {
    true
}
