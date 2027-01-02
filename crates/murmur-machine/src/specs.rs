//! What this machine is.

use std::path::Path;

use murmur_proto::{Family, Known, Missing, Specs};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, Product, RefreshKind, System};

use crate::disks::disks;

const FAMILY: Family = if cfg!(target_os = "linux") {
    Family::Linux
} else if cfg!(target_os = "macos") {
    Family::Macos
} else if cfg!(windows) {
    Family::Windows
} else {
    Family::Other
};

fn told(text: Option<String>) -> Known<String> {
    let text = text.map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "));
    Known::or(text.filter(|text| !text.is_empty()), Missing::NotTold)
}

/// Whether this computer can run without a cable, so that it is probably carried away.
pub fn has_battery() -> bool {
    battery(Path::new("/")).value().is_some()
}

/// Takes up to a second on macOS and Windows, so ask once and keep it.
pub fn specs() -> Specs {
    let parts = RefreshKind::nothing()
        .with_cpu(CpuRefreshKind::nothing())
        .with_memory(MemoryRefreshKind::nothing().with_ram());
    let system = System::new_with_specifics(parts).ok();
    let cpus = system.as_ref().map_or(&[][..], |system| system.cpus());
    let brand = cpus.first().map(|cpu| cpu.brand().to_owned());
    let cores = System::physical_core_count().ok();
    // The long one names the edition of Windows, and the name of a macOS.
    let name = match FAMILY {
        Family::Windows => System::long_os_version(),
        _ => System::name(),
    };
    Specs {
        family: FAMILY,
        system: told(name.ok().or_else(|| System::long_os_version().ok())),
        // Rolling systems have none.
        version: told(System::os_version().ok()),
        kernel: told(System::kernel_version().ok()),
        architecture: System::cpu_arch(),
        model: told(model()),
        cpu: told(brand),
        cores: Known::or(
            cores.and_then(|count| u32::try_from(count).ok()),
            Missing::NotTold,
        ),
        threads: u32::try_from(cpus.len()).unwrap_or(u32::MAX),
        memory: system.as_ref().map_or(0, System::total_memory),
        gpus: gpus(),
        disks: disks(),
        started: Known::or(
            System::boot_time().ok().map(|seconds| seconds * 1000),
            Missing::Failed,
        ),
        has_battery: battery(Path::new("/")).value().is_some(),
    }
}

/// Boards that somebody built into a case are often called "To be filled".
fn model() -> Option<String> {
    let is_real = |text: &String| {
        let text = text.trim().to_lowercase();
        let empty = [
            "",
            "to be filled by o.e.m.",
            "system product name",
            "default string",
        ];
        !empty.contains(&text.as_str()) && text != "system manufacturer"
    };
    let name = Product::name().ok().filter(is_real)?;
    let maker = Product::vendor_name().ok().filter(is_real);
    match maker {
        Some(maker) if !name.to_lowercase().contains(&maker.to_lowercase()) => {
            Some(format!("{maker} {name}"))
        }
        _ => Some(name),
    }
}

fn gpus() -> Known<Vec<String>> {
    let names = crate::here::gpus().into_iter().map(|gpu| gpu.name);
    let names: Vec<_> = names.collect();
    Known::or(
        Some(names).filter(|names| !names.is_empty()),
        Missing::NotTold,
    )
}

#[cfg(target_os = "linux")]
pub(crate) fn battery(root: &Path) -> Known<murmur_proto::Battery> {
    Known::or(crate::linux::battery(root), Missing::NotOnThisSystem)
}

#[cfg(target_os = "macos")]
pub(crate) fn battery(_: &Path) -> Known<murmur_proto::Battery> {
    let Some(said) = crate::say("/usr/sbin/ioreg", &["-rn", "AppleSmartBattery"]) else {
        return Known::Missing(Missing::Failed);
    };
    Known::or(crate::macos::battery(&said), Missing::NotOnThisSystem)
}

#[cfg(windows)]
pub(crate) fn battery(_: &Path) -> Known<murmur_proto::Battery> {
    let arguments = ["-NoProfile", "-NonInteractive", "-Command"];
    let arguments = [&arguments[..], &[crate::windows::BATTERY]].concat();
    match crate::say("powershell.exe", &arguments) {
        Some(said) => Known::or(crate::windows::battery(&said), Missing::NotOnThisSystem),
        None => Known::Missing(Missing::Failed),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub(crate) fn battery(_: &Path) -> Known<murmur_proto::Battery> {
    Known::Missing(Missing::NotOnThisSystem)
}
