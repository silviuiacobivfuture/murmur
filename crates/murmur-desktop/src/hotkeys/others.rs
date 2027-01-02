//! Programs that take keys in a way which the system does not tell murmur.

use super::Hotkeys;

/// One of the keys that PowerToys has on Windows, and the name of its part.
pub fn powertoys(hotkeys: &Hotkeys) -> Option<(String, &'static str)> {
    #[cfg(windows)]
    {
        let folder = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
        let folder = folder.join(r"Microsoft\PowerToys");
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
        in_settings(
            hotkeys,
            &read("settings.json")?,
            &read(r"AdvancedPaste\settings.json").unwrap_or_default(),
        )
    }
    #[cfg(not(windows))]
    {
        let _ = hotkeys;
        None
    }
}

/// Whether VoiceOver of macOS reads the screen now. It has Ctrl+Option for itself, with and
/// without Command.
pub fn voice_over_runs() -> bool {
    #[cfg(target_os = "macos")]
    {
        let mut look = std::process::Command::new("/usr/bin/pgrep");
        let found = look.args(["-x", "VoiceOver"]).output();
        found.is_ok_and(|output| output.status.success())
    }
    #[cfg(not(target_os = "macos"))]
    false
}

/// From its own settings: which parts are on, and the keys of Advanced Paste.
#[cfg(any(windows, test))]
fn in_settings(hotkeys: &Hotkeys, all: &str, paste: &str) -> Option<(String, &'static str)> {
    use serde_json::Value;

    const PART: &str = "PowerToys (Advanced Paste)";
    let all: Value = serde_json::from_str(all.trim_start_matches('\u{feff}')).ok()?;
    // Without a word, the part is on.
    if all["enabled"]["AdvancedPaste"] == Value::Bool(false) {
        return None;
    }
    let paste: Value = serde_json::from_str(paste.trim_start_matches('\u{feff}')).ok()?;
    let keys = paste["properties"].as_object()?.values();
    let taken = keys.filter_map(|key| {
        let held = |name: &str| key[name].as_bool();
        let code = u8::try_from(key["code"].as_u64()?).ok()?;
        let name = match code {
            0xBB => "Equal".to_owned(),
            b'A'..=b'Z' | b'0'..=b'9' => char::from(code).to_string(),
            _ => return None,
        };
        let held = [
            (held("win")?, "Super"),
            (held("ctrl")?, "Ctrl"),
            (held("alt")?, "Alt"),
            (held("shift")?, "Shift"),
        ];
        let held = held.into_iter().filter_map(|(is, name)| is.then_some(name));
        let text = held.chain([name.as_str()]).collect::<Vec<_>>().join("+");
        text.parse::<super::Combo>().ok()
    });
    let taken: Vec<_> = taken.collect();
    let mut ours = hotkeys.all().map(|(_, combo)| combo);
    let found = ours.find(|combo| taken.contains(combo))?;
    Some((found.to_string(), PART))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_of_powertoys_is_found_in_its_settings() {
        let on = r#"{"enabled":{"AdvancedPaste":true}}"#;
        let paste = |alt: bool| {
            let key = format!(r#"{{"win":true,"ctrl":true,"alt":{alt},"shift":false,"code":86}}"#);
            format!(
                "\u{feff}{{\"properties\":{{\"ShowCustomPreview\":true,\
                 \"paste-as-plain-hotkey\":{key}}}}}"
            )
        };
        let usual = Hotkeys::default();
        let found = in_settings(&usual, on, &paste(true)).unwrap();
        assert_eq!(
            found,
            ("Ctrl+Alt+Super+V".into(), "PowerToys (Advanced Paste)")
        );
        assert_eq!(in_settings(&usual, on, &paste(false)), None);
        let off = on.replace("true", "false");
        assert_eq!(in_settings(&usual, &off, &paste(true)), None);
        assert_eq!(in_settings(&usual, on, ""), None);
    }
}
