//! What was pasted last stays on the clipboard only as long as a small program of murmur runs
//! (`murmur hold`). systemd ends all that a service started when the service restarts. So
//! these programs leave the service first, and nothing that was copied gets lost in an update.

use super::System;

const SERVICE: &str = "/murmur.service";

/// Those that are in the service now. Only Linux has them there.
pub(super) fn below_service() -> Vec<u32> {
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let pids = all.filter_map(|entry| entry.file_name().to_str()?.parse().ok());
    pids.filter(|pid| is_holder(*pid)).collect()
}

fn is_holder(pid: u32) -> bool {
    let read = |name: &str| std::fs::read(format!("/proc/{pid}/{name}")).unwrap_or_default();
    let line = read("cmdline");
    let words: Vec<_> = line.split(|byte| *byte == 0).collect();
    let is_murmur = words.first().is_some_and(|program| {
        let program = String::from_utf8_lossy(program);
        program
            .rsplit('/')
            .next()
            .is_some_and(|name| name.starts_with("murmur"))
    });
    is_murmur && words.get(1) == Some(&&b"hold"[..]) && is_in_service(&read("cgroup"))
}

fn is_in_service(groups: &[u8]) -> bool {
    let groups = String::from_utf8_lossy(groups);
    groups.lines().any(|line| line.ends_with(SERVICE))
}

/// Moves them into a unit of their own. If that fails, the clipboard is empty after the
/// restart, as it was before 0.9, and everything else goes on.
pub(super) fn take_out(system: &mut dyn System) {
    let pids: Vec<_> = system.holders().iter().map(u32::to_string).collect();
    if pids.is_empty() {
        return;
    }
    let unit = format!("murmur-clipboard-{}.scope", std::process::id());
    let count = pids.len().to_string();
    let mut call = vec!["--user", "call", "org.freedesktop.systemd1"];
    call.extend([
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
        "StartTransientUnit",
        "ssa(sv)a(sa(sv))",
    ]);
    call.extend([&*unit, "fail", "1", "PIDs", "au", &count]);
    call.extend(pids.iter().map(String::as_str));
    // No other units with it.
    call.push("0");
    let _ = system.run("busctl", &call);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_service_started_is_in_it() {
        let own = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/murmur.service\n";
        assert!(is_in_service(own.as_bytes()));
        for other in [
            "0::/app.slice/other.service\n",
            "0::/x/murmur.service/sub\n",
            "",
        ] {
            assert!(!is_in_service(other.as_bytes()), "{other}");
        }
        assert!(!is_holder(std::process::id()));
    }
}
