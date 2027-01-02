//! When a machine warns its Human about itself.

use serde::{Deserialize, Serialize};

use crate::Failure;

/// When a machine warns. Each kind can be turned off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WarningLimits {
    /// Less than this share of a disk is free, and less than `disk_bytes`. 0 is off.
    pub disk: u16,
    pub disk_bytes: u64,
    /// A sensor is as hot as the system allows.
    pub heat: bool,
    /// Less than this share of the memory is available. 0 is off.
    pub memory: u16,
}

impl Default for WarningLimits {
    fn default() -> Self {
        Self {
            disk: 100,
            disk_bytes: 50_000_000_000,
            heat: true,
            memory: 50,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    pub kind: WarningKind,
    /// The disk, or the part that is hot, see `hot_part`. Empty for memory.
    pub about: String,
    pub since: u64,
    /// How hot the part was, in tenths of a degree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heat: Option<i32>,
    /// From here on it is too hot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<i32>,
}

/// The parts of a machine that a Human knows, and how their sensors are called.
const PARTS: [(&str, &[&str]); 6] = [
    (
        "Graphics card",
        &[
            "gpu", "nouveau", "nvidia", "radeon", "i915", "xe ", "graphics",
        ],
    ),
    (
        "Processor",
        &[
            "coretemp",
            "k10temp",
            "zenpower",
            "cpu",
            "pkg_temp",
            "package",
            "processor",
            "tctl",
            "tdie",
            "pmu",
            "soc",
        ],
    ),
    ("Disk", &["nvme", "drivetemp", "ssd", "nand", "disk"]),
    (
        "Wi-Fi card",
        &["iwlwifi", "ath1", "mt76", "mt79", "wifi", "wlan"],
    ),
    ("Battery", &["bat", "gas gauge"]),
    ("Memory", &["spd5118", "jc42", "dimm", "memory"]),
];

/// The part of a machine that a sensor is in. What is unknown keeps the name of the sensor.
pub fn hot_part(sensor: &str) -> &str {
    let name = sensor.to_lowercase() + " ";
    let is_in = |(_, words): &&(&str, &[&str])| words.iter().any(|word| name.contains(word));
    PARTS.iter().find(is_in).map_or(sensor, |(part, _)| part)
}

/// For a sentence: "the processor", or "a part (acpitz)".
fn said(about: &str) -> String {
    if about.is_empty() {
        return "a part".into();
    }
    match PARTS.iter().any(|(part, _)| *part == about) {
        // Wi-Fi keeps its large letter.
        true if about.starts_with("Wi-Fi") => format!("the {about}"),
        true => format!("the {}", about.to_lowercase()),
        false => format!("a part ({about})"),
    }
}

/// In tenths of a degree.
pub fn degrees(tenths: i32) -> String {
    format!("{} °C", (tenths + 5).div_euclid(10))
}

impl Warning {
    /// Without a time. Text of another machine must be cleaned before.
    pub fn words(&self) -> String {
        let about = self.about.as_str();
        match self.kind {
            WarningKind::DiskFull => format!("The disk {about} is almost full"),
            WarningKind::TooHot => {
                let part = said(about);
                let reached = self.reached();
                let first = if part.starts_with("the ") { "T" } else { "A" };
                format!("{first}{} is too hot{reached}", &part[1..])
            }
            WarningKind::MemoryShort => "Little memory is left".into(),
            WarningKind::NoNotices => "It cannot show notifications".into(),
            WarningKind::Other => "Something needs a look".into(),
        }
    }

    /// With its machine, as its problem says it: "the processor of laptop is too hot: 101 °C
    /// (limit 100 °C)".
    pub fn on(&self, machine: &str) -> String {
        let about = &self.about;
        match self.kind {
            WarningKind::DiskFull => format!("the disk {about} on {machine} is almost full"),
            WarningKind::TooHot => {
                format!("{} of {machine} is too hot{}", self.part(), self.reached())
            }
            WarningKind::NoNotices => format!("{machine} cannot show notifications"),
            WarningKind::MemoryShort | WarningKind::Other => {
                format!("{machine} has almost no memory left")
            }
        }
    }

    /// Whether a problem is this warning. How hot it was can differ.
    pub fn is_told_by(&self, machine: &str, failure: &Failure) -> bool {
        let cool = Self {
            heat: None,
            limit: None,
            ..self.clone()
        };
        failure.message.starts_with(&cool.on(machine))
    }

    /// ": 101 °C (limit 100 °C)", as far as it is known.
    pub fn reached(&self) -> String {
        let limit = self
            .limit
            .map_or_else(String::new, |limit| format!(" (limit {})", degrees(limit)));
        self.heat
            .map_or_else(String::new, |heat| format!(": {}{limit}", degrees(heat)))
    }

    /// The part in the middle of a sentence.
    pub fn part(&self) -> String {
        said(&self.about)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningKind {
    DiskFull,
    TooHot,
    MemoryShort,
    /// murmur tried to show a notification there, and nothing could.
    NoNotices,
    #[serde(other)]
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hot_part_has_a_name_that_a_human_knows() {
        for (sensor, part) in [
            ("coretemp Package id 0", "Processor"),
            ("coretemp Core 3", "Processor"),
            ("amdgpu edge", "Graphics card"),
            ("GPU die", "Graphics card"),
            ("nvme Composite", "Disk"),
            ("iwlwifi_1", "Wi-Fi card"),
            ("BAT0", "Battery"),
            ("acpitz", "acpitz"),
        ] {
            assert_eq!(hot_part(sensor), part, "{sensor}");
            assert_eq!(hot_part(part), part);
        }
    }

    #[test]
    fn a_problem_is_known_as_its_warning_whatever_the_heat_was() {
        let of = |kind, about: &str, heat| Warning {
            kind,
            about: about.into(),
            since: 1,
            heat,
            limit: heat,
        };
        let problem = |warning: &Warning| Failure {
            code: String::new(),
            message: warning.on("alpha"),
            why: String::new(),
            fix: String::new(),
        };
        let all = [
            of(WarningKind::DiskFull, "/", None),
            of(WarningKind::DiskFull, "/home", None),
            of(WarningKind::TooHot, "Processor", Some(900)),
            of(WarningKind::MemoryShort, "", None),
            of(WarningKind::NoNotices, "", None),
        ];
        for (place, one) in all.iter().enumerate() {
            let problem = problem(one);
            let known = all.iter().map(|other| other.is_told_by("alpha", &problem));
            let known: Vec<_> = known.collect();
            assert_eq!(known.iter().position(|known| *known), Some(place));
            assert_eq!(known.iter().filter(|known| **known).count(), 1);
            assert!(!one.is_told_by("beta", &problem));
        }
        let hotter = of(WarningKind::TooHot, "Processor", Some(1010));
        assert!(all[2].is_told_by("alpha", &problem(&hotter)));
    }

    #[test]
    fn a_warning_says_how_hot_it_was_and_what_the_limit_is() {
        let hot = |about: &str, heat, limit| Warning {
            kind: WarningKind::TooHot,
            about: about.into(),
            since: 1,
            heat,
            limit,
        };
        let words = |about, heat, limit| hot(about, heat, limit).words();
        let whole = "The processor is too hot: 101 °C (limit 100 °C)";
        assert_eq!(words("Processor", Some(1010), Some(1000)), whole);
        assert_eq!(words("Wi-Fi card", None, None), "The Wi-Fi card is too hot");
        assert_eq!(words("acpitz", None, None), "A part (acpitz) is too hot");
        assert_eq!(words("", None, None), "A part is too hot");
    }
}
