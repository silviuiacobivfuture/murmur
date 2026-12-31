//! What the trial keeps in its folder: its keys, the subscriptions, and what each
//! phone reported.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs::{self, OpenOptions},
    io::Write as _,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{Fallible, certificates::Trial, push::Subscription};

const KEYS: &str = "trial.json";
const PHONES: &str = "phones.json";
/// Anybody on the network can report.
const MOST_PHONES: usize = 20;
/// What a phone can report, with the words for it.
pub const CHECKS: [(&str, &str); 11] = [
    ("trusted", "The phone trusts the certificate"),
    ("secure", "The page is secure"),
    ("limit", "A certificate outside the limit is refused"),
    ("worker", "The background part of the page runs"),
    ("installed", "The page was opened from the Home Screen"),
    ("code", "The app got its one-time code"),
    ("permission", "Notifications are allowed"),
    ("subscription", "The phone has an address for notifications"),
    ("offline", "The app opened while the machine was off"),
    ("push", "A notification arrived"),
    ("key", "The app kept its own key after it was closed"),
];

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Found {
    pub ok: bool,
    #[serde(default)]
    pub detail: String,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Phone {
    pub device: String,
    pub found: BTreeMap<String, Found>,
    pub subscription: Option<Subscription>,
}

pub struct Record {
    pub trial: Trial,
    folder: PathBuf,
    phones: Mutex<BTreeMap<String, Phone>>,
}

impl Record {
    /// Goes on with the trial in this folder, or begins one.
    pub fn create(folder: &Path, address: IpAddr, name: Option<&str>) -> Fallible<Self> {
        fs::create_dir_all(folder)?;
        if !folder.join(KEYS).exists() {
            write(&folder.join(KEYS), &Trial::new(address, name)?)?;
        }
        let record = Self::open(folder)?;
        if record.trial.address != address {
            let old = record.trial.address;
            return Err(format!("this folder is for {old}. Choose another folder").into());
        }
        Ok(record)
    }

    pub fn open(folder: &Path) -> Fallible<Self> {
        let trial = read(&folder.join(KEYS))
            .map_err(|error| format!("there is no trial in this folder: {error}"))?;
        let phones = folder.join(PHONES);
        let phones = if phones.exists() {
            read(&phones)?
        } else {
            BTreeMap::new()
        };
        Ok(Self {
            trial,
            folder: folder.to_owned(),
            phones: Mutex::new(phones),
        })
    }

    fn phones(&self) -> MutexGuard<'_, BTreeMap<String, Phone>> {
        self.phones.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, who: &str, device: &str, change: impl FnOnce(&mut Phone)) -> Fallible<()> {
        let mut phones = self.phones();
        if !phones.contains_key(who) && phones.len() >= MOST_PHONES {
            return Err("too many phones reported. Use a new folder".into());
        }
        let phone = phones.entry(who.to_owned()).or_default();
        device.clone_into(&mut phone.device);
        change(phone);
        write(&self.folder.join(PHONES), &*phones)
    }

    /// Prints and keeps what is new.
    pub fn report(&self, who: &str, device: &str, what: &str, found: Found) -> Fallible<()> {
        let words = CHECKS.iter().find(|(key, _)| *key == what);
        let (_, words) = words.ok_or("unknown report")?;
        let known = self
            .phones()
            .get(who)
            .and_then(|p| p.found.get(what).cloned());
        if known.as_ref() == Some(&found) {
            return Ok(());
        }
        println!("{device}: {}", line(words, &found));
        self.change(who, device, |phone| {
            phone.found.insert(what.to_owned(), found);
        })
    }

    /// Returns whether it is new.
    pub fn subscribe(&self, who: &str, device: &str, new: Subscription) -> Fallible<bool> {
        let had = self.phones().get(who).and_then(|p| p.subscription.clone());
        let is_new = had.as_ref() != Some(&new);
        self.change(who, device, |phone| phone.subscription = Some(new))?;
        Ok(is_new)
    }

    pub fn subscriptions(&self) -> Vec<(String, Subscription)> {
        let phones = self.phones();
        let all = phones.iter();
        all.filter_map(|(who, phone)| Some((who.clone(), phone.subscription.clone()?)))
            .collect()
    }

    pub fn name(&self, who: &str) -> String {
        let phones = self.phones();
        phones
            .get(who)
            .map(|p| p.device.clone())
            .unwrap_or_default()
    }

    pub fn results(&self) -> String {
        let phones = self.phones();
        if phones.is_empty() {
            return "No phone reported anything yet.".into();
        }
        let mut all = String::new();
        for phone in phones.values() {
            let _ = writeln!(all, "{}", phone.device);
            for (key, words) in CHECKS {
                let said = match phone.found.get(key) {
                    Some(found) => line(words, found),
                    None => format!("not tried  {words}"),
                };
                let _ = writeln!(all, "  {said}");
            }
        }
        all
    }
}

fn line(words: &str, found: &Found) -> String {
    let state = if found.ok { "works    " } else { "FAILED   " };
    let detail = if found.detail.is_empty() {
        String::new()
    } else {
        format!(": {}", found.detail)
    };
    format!("{state}  {words}{detail}")
}

/// Text of others, safe to show in a terminal.
pub fn printable(text: &str, most: usize) -> String {
    let is_plain = |c: &char| c.is_ascii_graphic() || *c == ' ' || c.is_alphanumeric();
    text.chars().filter(is_plain).take(most).collect()
}

fn read<T: DeserializeOwned>(path: &Path) -> Fallible<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

/// Only for the user who runs the trial. Never half written.
fn write<T: Serialize>(path: &Path, value: &T) -> Fallible<()> {
    let new = path.with_extension("new");
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&new)?;
    file.write_all(&serde_json::to_vec_pretty(value)?)?;
    file.sync_all()?;
    Ok(fs::rename(new, path)?)
}
