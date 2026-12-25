//! Reads the parts of an i3 config that matter for hotkeys: variables,
//! includes, modes and bindings. It never runs anything.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use crate::{
    DesktopError,
    hotkeys::{Combo, Key, Modifiers},
};

/// Bounds the work for configs that include far too much.
const MAX_FILES: usize = 200;

/// Where the Human's folders are. Given explicitly, so that nothing here
/// depends on the environment.
#[derive(Debug, Clone)]
pub struct Folders {
    pub home: PathBuf,
    /// Usually `~/.config`.
    pub config: PathBuf,
}

impl Folders {
    /// From the environment. `None` if there is no home folder.
    pub fn current() -> Option<Self> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|folder| !folder.is_empty())
            .map_or_else(|| home.join(".config"), PathBuf::from);
        Some(Self { home, config })
    }

    /// The Human's own config, in the order i3 looks for it.
    pub fn i3_config(&self) -> Result<PathBuf, DesktopError> {
        [self.home.join(".i3/config"), self.config.join("i3/config")]
            .into_iter()
            .find(|path| path.is_file())
            .ok_or(DesktopError::NoI3Config)
    }
}

/// A key binding found in the config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub(crate) combo: Combo,
    pub file: PathBuf,
    pub line: usize,
    /// `None` for normal use, else the mode it belongs to.
    pub mode: Option<String>,
    pub command: String,
}

#[derive(Debug, Default)]
pub(crate) struct Config {
    pub bindings: Vec<Binding>,
    /// Absolute patterns from `include` lines.
    pub includes: Vec<String>,
    /// All text, to find programs with hotkeys of their own.
    pub mentions_moonlight: bool,
}

impl Config {
    /// Whether a file at this path would be read, even if it does not exist.
    pub fn includes(&self, path: &Path) -> bool {
        let options = glob::MatchOptions {
            require_literal_separator: true,
            require_literal_leading_dot: true,
            ..glob::MatchOptions::default()
        };
        self.includes.iter().any(|include| {
            glob::Pattern::new(include)
                .is_ok_and(|pattern| pattern.matches_path_with(path, options))
        })
    }
}

/// Reads a config with everything it includes, except the file `skip`.
pub(crate) fn read(path: &Path, folders: &Folders, skip: &Path) -> Result<Config, DesktopError> {
    let mut reader = Reader {
        folders,
        skip,
        seen: HashSet::new(),
        variables: Vec::new(),
        config: Config::default(),
    };
    reader.file(path)?;
    Ok(reader.config)
}

struct Reader<'a> {
    folders: &'a Folders,
    skip: &'a Path,
    seen: HashSet<PathBuf>,
    /// Longest name first, so that `$mod` does not match inside `$mode`.
    variables: Vec<(String, String)>,
    config: Config,
}

impl Reader<'_> {
    fn file(&mut self, path: &Path) -> Result<(), DesktopError> {
        let real = fs::canonicalize(path).map_err(|error| DesktopError::file(path, &error))?;
        if self.seen.len() >= MAX_FILES || !self.seen.insert(real) {
            return Ok(());
        }
        let text = fs::read(path).map_err(|error| DesktopError::file(path, &error))?;
        let text = String::from_utf8_lossy(&text);
        let lines = logical_lines(&text);
        // i3 collects a file's variables before it replaces any of them.
        for (_, line) in &lines {
            self.variable(line);
        }

        let mut mode: Option<String> = None;
        // Blocks such as `bar { }` have their own rules and no hotkeys.
        let mut skipped_depth = 0usize;
        for (number, line) in lines {
            let line = self.replace(&line);
            if line.to_ascii_lowercase().contains("moonlight") {
                self.config.mentions_moonlight = true;
            }
            if line.starts_with('}') {
                if skipped_depth > 0 {
                    skipped_depth -= 1;
                } else {
                    mode = None;
                }
                continue;
            }
            let (word, rest) = split_word(&line);
            if skipped_depth > 0 {
                skipped_depth += usize::from(line.ends_with('{'));
                continue;
            }
            match word.to_ascii_lowercase().as_str() {
                "mode" if line.ends_with('{') => {
                    let rest = rest.strip_prefix("--pango_markup").unwrap_or(rest);
                    let name = rest.trim_end_matches('{').trim().trim_matches('"');
                    mode = (name != "default").then(|| name.to_owned());
                }
                "bindsym" | "bindcode" => {
                    let is_code = word.eq_ignore_ascii_case("bindcode");
                    if let Some((combo, command)) = binding(rest, is_code) {
                        self.config.bindings.push(Binding {
                            combo,
                            file: path.to_owned(),
                            line: number,
                            mode: mode.clone(),
                            command,
                        });
                    }
                }
                "include" => self.include(path, rest),
                _ if line.ends_with('{') => skipped_depth += 1,
                _ => {}
            }
        }
        Ok(())
    }

    fn variable(&mut self, line: &str) {
        let (word, rest) = split_word(line);
        let (name, value) = split_word(rest);
        if !name.starts_with('$') {
            return;
        }
        let value = if word.eq_ignore_ascii_case("set") {
            value
        } else if word.eq_ignore_ascii_case("set_from_resource") {
            // The X resource is unknown here, so the fallback has to do.
            split_word(value).1
        } else {
            return;
        };
        let value = self.replace(value);
        self.variables.retain(|(known, _)| known != name);
        self.variables.push((name.to_owned(), value));
        self.variables
            .sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    }

    fn replace(&self, line: &str) -> String {
        let mut result = String::with_capacity(line.len());
        let mut rest = line;
        while let Some(at) = rest.find('$') {
            let (before, from) = rest.split_at(at);
            result.push_str(before);
            let known = self
                .variables
                .iter()
                .find(|(name, _)| from.starts_with(name.as_str()));
            rest = match known {
                Some((name, value)) => {
                    result.push_str(value);
                    from.get(name.len()..).unwrap_or_default()
                }
                None => {
                    result.push('$');
                    from.get(1..).unwrap_or_default()
                }
            };
        }
        result.push_str(rest);
        result
    }

    fn include(&mut self, from: &Path, pattern: &str) {
        let pattern = pattern.trim().trim_matches(['"', '\'']);
        // i3 would run commands in backquotes. That is not worth the risk.
        if pattern.is_empty() || pattern.contains(['`', '(']) {
            return;
        }
        let home = self.folders.home.to_string_lossy();
        let config = self.folders.config.to_string_lossy();
        let expanded = pattern
            .replace("${XDG_CONFIG_HOME}", &config)
            .replace("$XDG_CONFIG_HOME", &config)
            .replace("${HOME}", &home)
            .replace("$HOME", &home);
        let expanded = match expanded.strip_prefix("~/") {
            Some(rest) => format!("{home}/{rest}"),
            None => expanded,
        };
        let folder = from.parent().unwrap_or(Path::new("/"));
        let absolute = folder.join(expanded).to_string_lossy().into_owned();
        let files = glob::glob(&absolute).map(|found| found.flatten().collect::<Vec<_>>());
        self.config.includes.push(absolute);
        for file in files.unwrap_or_default() {
            if file != self.skip && file.is_file() {
                // i3 also carries on without a file it cannot read.
                let _ = self.file(&file);
            }
        }
    }
}

/// Lines with their numbers, without comments and with continuations joined.
fn logical_lines(text: &str) -> Vec<(usize, String)> {
    let mut lines: Vec<(usize, String)> = Vec::new();
    let mut continues = false;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if !continues && (trimmed.is_empty() || trimmed.starts_with('#')) {
            continue;
        }
        let (part, more) = match trimmed.strip_suffix('\\') {
            Some(part) => (part.trim_end(), true),
            None => (trimmed, false),
        };
        match lines.last_mut() {
            Some((_, line)) if continues => {
                line.push(' ');
                line.push_str(part);
            }
            _ => lines.push((index + 1, part.to_owned())),
        }
        continues = more;
    }
    lines
}

fn split_word(line: &str) -> (&str, &str) {
    let line = line.trim_start();
    match line.split_once(char::is_whitespace) {
        Some((word, rest)) => (word, rest.trim_start()),
        None => (line, ""),
    }
}

/// The combination and command of a binding. `None` if it is for a mouse button
/// or a key or modifier that murmur never uses, which cannot be in conflict.
fn binding(rest: &str, is_code: bool) -> Option<(Combo, String)> {
    let mut rest = rest;
    let combo = loop {
        let (word, after) = split_word(rest);
        rest = after;
        if !word.starts_with("--") {
            break word;
        }
    };
    let mut modifiers = Modifiers::default();
    let mut key = None;
    for part in combo.split('+') {
        if modifiers.add(part) {
            continue;
        }
        let found = if is_code {
            part.parse().ok().and_then(Key::from_keycode)
        } else {
            Key::parse(part)
        };
        if key.replace(found?).is_some() {
            return None;
        }
    }
    let combo = Combo {
        modifiers,
        key: key?,
    };
    Some((combo, rest.to_owned()))
}
