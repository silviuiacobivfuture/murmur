//! What this machine is, how busy it is, and what fills its disks.
//!
//! The parts that need the system's own functions come from `sysinfo`: they are
//! `unsafe` on macOS and Windows, and no code of murmur is. Everything else is read
//! from files and small programs of the system, by code that is tested with samples.
//!
//! Nothing here waits, runs by itself or keeps a history. The daemon decides when.

mod disks;
#[cfg_attr(target_os = "linux", path = "here/linux.rs")]
#[cfg_attr(not(target_os = "linux"), path = "here/other.rs")]
mod here;
mod linux;
mod load;
mod macos;
mod meter;
mod other;
mod scan;
mod signs;
mod specs;
#[cfg(test)]
mod tests;
mod windows;

pub use meter::{Meter, Reading};
pub use scan::{Problem, Scans};
pub use signs::booted;
pub use specs::{has_battery, specs};

/// Tenths of a percent.
fn share(part: u64, all: u64) -> u16 {
    match all {
        0 => 0,
        _ => u16::try_from(u128::from(part) * 1000 / u128::from(all)).unwrap_or(1000),
    }
}

/// Tenths of a percent, from a percentage.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is between 0 and 1000"
)]
fn tenths(percent: f32) -> u16 {
    match percent.is_finite() {
        true => (percent * 10.0).round().clamp(0.0, 1000.0) as u16,
        false => 0,
    }
}

/// Tenths of a degree. `None` for what a broken or missing sensor says.
#[expect(clippy::cast_possible_truncation, reason = "it is a small number")]
fn degrees(celsius: f32) -> Option<i32> {
    (celsius > -40.0 && celsius < 200.0 && celsius != 0.0).then(|| (celsius * 10.0).round() as i32)
}

/// What a small program of the system says.
#[cfg_attr(target_os = "linux", expect(dead_code, reason = "Linux has files"))]
fn say(program: &str, arguments: &[&str]) -> Option<String> {
    let mut command = std::process::Command::new(program);
    command.args(arguments).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    let output = command.output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    output.status.success().then_some(text)
}
