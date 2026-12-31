//! What the numbers of a machine are in words, and what they sum up to. The page has
//! the same in `machine/watch.js`.

use murmur_proto::{
    Disk, Family, Heat, Known, Live, Missing, Point, Specs, Speed, Swap, SwapKind, Warning,
    WarningKind,
};

use crate::text;

pub fn percent(tenths: u16) -> String {
    format!("{} %", (tenths + 5) / 10)
}

pub fn degrees(tenths: i32) -> String {
    format!("{} °C", (f64::from(tenths) / 10.0).round())
}

pub fn speed(bytes: u64) -> String {
    format!("{}/s", text::size(bytes))
}

pub fn per_mille(part: u64, all: u64) -> u16 {
    match all {
        0 => 0,
        _ => (part as f64 / all as f64 * 1000.0)
            .round()
            .clamp(0.0, 1000.0) as u16,
    }
}

pub fn swap_name(kind: SwapKind) -> &'static str {
    match kind {
        SwapKind::Zram => "Swap (zram)",
        SwapKind::PageFile => "Page file",
        SwapKind::Swap | SwapKind::Other => "Swap",
    }
}

pub fn swap_sum(swap: &Swap) -> (u64, u64) {
    let used = swap.places.iter().map(|place| place.used).sum();
    (used, swap.places.iter().map(|place| place.total).sum())
}

/// How near a sensor is to where its system calls it hot, in tenths of a percent.
pub fn heat_share(heat: &Heat) -> f64 {
    let end = heat.critical.or(heat.high).filter(|end| *end > 0);
    f64::from(heat.now) / f64::from(end.unwrap_or(1000))
}

pub fn hottest(live: &Live) -> Option<&Heat> {
    let all = live.heat.value()?.iter();
    all.max_by(|a, b| heat_share(a).total_cmp(&heat_share(b)))
}

pub fn full_share(disk: &Disk) -> u16 {
    per_mille(disk.total.saturating_sub(disk.available), disk.total)
}

/// The disk with the least room.
pub fn fullest(live: &Live) -> Option<&Disk> {
    let all = live.disks.iter();
    all.filter(|disk| !disk.removable && disk.total > 0)
        .max_by_key(|disk| full_share(disk))
}

pub fn net_sum(live: &Live) -> Speed {
    let real = live.nets.iter().filter(|net| net.is_real);
    real.fold(Speed::default(), |sum, net| Speed {
        read: sum.read + net.speed.read,
        written: sum.written + net.speed.written,
    })
}

pub fn point_of(live: &Live) -> Point {
    let (used, total) = swap_sum(&live.swap);
    Point {
        at: live.at,
        cpu: live.cpu.all,
        memory: per_mille(live.memory.used, live.memory.total),
        swap: per_mille(used, total),
        heat: hottest(live).map(|heat| heat.now),
        net: net_sum(live),
        disk: live.disk_speed.value().copied(),
        disk_full: fullest(live).map_or(0, full_share),
    }
}

/// Such as "macOS does not give the temperature", and never a zero.
pub fn missing_words(missing: Missing, what: &str, specs: Option<&Specs>) -> String {
    let system = match specs.map(|specs| specs.family) {
        Some(Family::Linux) => "Linux",
        Some(Family::Macos) => "macOS",
        Some(Family::Windows) => "Windows",
        _ => "This system",
    };
    match missing {
        Missing::NotOnThisSystem => format!("{system} does not give {what}"),
        Missing::NotTold => format!("The hardware does not give {what}"),
        other => {
            let what = what.strip_prefix("the ").unwrap_or(what);
            format!("No {what}: {}", other.words())
        }
    }
}

/// The value, or why there is none.
pub fn told<T>(known: &Known<T>, what: &str, specs: Option<&Specs>) -> Result<T, String>
where
    T: Clone,
{
    match known {
        Known::Is(value) => Ok(value.clone()),
        Known::Missing(missing) => Err(missing_words(*missing, what, specs)),
    }
}

/// What is wrong there. The machine decides it, from its limits.
pub fn warning_words(warning: &Warning) -> String {
    let about = text::one_line(&warning.about, 60);
    let words = match warning.kind {
        WarningKind::DiskFull => format!("The disk {about} is almost full"),
        WarningKind::TooHot if about.is_empty() => "A sensor is too hot".into(),
        WarningKind::TooHot => format!("{about} is too hot"),
        WarningKind::MemoryShort => "Little memory is left".into(),
        WarningKind::Other => "Something needs a look".into(),
    };
    format!("{words}, for {}", text::span(warning.since, text::now()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_system_does_not_give_is_said_and_no_zero() {
        let words = |missing| missing_words(missing, "the temperature", None);
        let system = "This system does not give the temperature";
        assert_eq!(words(Missing::NotOnThisSystem), system);
        let rights = "No temperature: only an administrator can read it";
        assert_eq!(words(Missing::NeedsRights), rights);
        let none: Known<u8> = Known::Missing(Missing::NotTold);
        let told = told(&none, "the model", None);
        assert_eq!(told.unwrap_err(), "The hardware does not give the model");
        // Nothing of nothing is no share.
        assert_eq!(per_mille(1, 0), 0);
        assert_eq!(percent(996), "100 %");
    }
}
