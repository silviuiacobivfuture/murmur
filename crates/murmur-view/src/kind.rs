//! What kind a file is. Its first bytes say more than its name, which the sender chose.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Pdf,
    Markdown,
    Table,
    Code(&'static str),
    Text,
    Sound,
    Video,
    /// A zip file with the name of an office document. Only its parts tell if it is one.
    Office,
    Other,
}

/// How many of the first bytes `kind` looks at, at most.
pub(crate) const HEAD: usize = 8192;

const SIGNS: [(&[u8], Kind); 13] = [
    (b"\x89PNG\r\n\x1a\n", Kind::Picture),
    (b"\xff\xd8\xff", Kind::Picture),
    (b"GIF87a", Kind::Picture),
    (b"GIF89a", Kind::Picture),
    (b"ID3\x02", Kind::Sound),
    (b"ID3\x03", Kind::Sound),
    (b"ID3\x04", Kind::Sound),
    (b"\xff\xfb", Kind::Sound),
    (b"\xff\xf3", Kind::Sound),
    (b"fLaC", Kind::Sound),
    (b"OggS", Kind::Sound),
    (b"\x1a\x45\xdf\xa3", Kind::Video),
    (b"PK\x05\x06", Kind::Other),
];

const OFFICE: [&str; 6] = ["docx", "xlsx", "pptx", "odt", "ods", "odp"];

/// Endings of files with code, and the name of the language.
const LANGUAGES: [(&str, &str); 52] = [
    ("bash", "shell"),
    ("bat", "batch"),
    ("c", "c"),
    ("cc", "cpp"),
    ("conf", "ini"),
    ("cpp", "cpp"),
    ("cs", "csharp"),
    ("css", "css"),
    ("dart", "dart"),
    ("diff", "diff"),
    ("go", "go"),
    ("h", "c"),
    ("hpp", "cpp"),
    ("htm", "html"),
    ("html", "html"),
    ("ini", "ini"),
    ("java", "java"),
    ("js", "javascript"),
    ("json", "json"),
    ("jsonl", "json"),
    ("jsx", "javascript"),
    ("kt", "kotlin"),
    ("less", "css"),
    ("lua", "lua"),
    ("mjs", "javascript"),
    ("nix", "nix"),
    ("patch", "diff"),
    ("php", "php"),
    ("pl", "perl"),
    ("plist", "xml"),
    ("ps1", "powershell"),
    ("py", "python"),
    ("r", "r"),
    ("rb", "ruby"),
    ("ron", "rust"),
    ("rs", "rust"),
    ("scala", "scala"),
    ("scss", "css"),
    ("sh", "shell"),
    ("sql", "sql"),
    ("svelte", "html"),
    ("svg", "xml"),
    ("swift", "swift"),
    ("tf", "hcl"),
    ("toml", "toml"),
    ("ts", "typescript"),
    ("tsx", "typescript"),
    ("vue", "html"),
    ("xml", "xml"),
    ("yaml", "yaml"),
    ("yml", "yaml"),
    ("zsh", "shell"),
];

pub(crate) fn ending(name: &str) -> String {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending);
    ending.unwrap_or_default().to_ascii_lowercase()
}

/// The language of a file with code.
pub fn language(name: &str) -> Option<&'static str> {
    if matches!(name, "Dockerfile" | "Makefile") {
        return Some("shell");
    }
    let ending = ending(name);
    let found = LANGUAGES.iter().find(|(known, _)| *known == ending);
    found.map(|(_, language)| *language)
}

/// `head` is the start of the file, 8 kB if it has as much.
pub fn kind(name: &str, head: &[u8]) -> Kind {
    let ending = ending(name);
    let is = |endings: &[&str]| endings.contains(&ending.as_str());
    if let Some((_, kind)) = SIGNS.iter().find(|(sign, _)| head.starts_with(sign)) {
        return match kind {
            Kind::Sound if is(&["ogv"]) => Kind::Video,
            kind => *kind,
        };
    }
    // Some programs write something before it.
    let start = &head[..head.len().min(1024)];
    if start.windows(5).any(|part| part == b"%PDF-") {
        return Kind::Pdf;
    }
    if head.starts_with(b"PK\x03\x04") {
        return if is(&OFFICE) {
            Kind::Office
        } else {
            Kind::Other
        };
    }
    if head.starts_with(b"RIFF") {
        match head.get(8..12) {
            Some(b"WEBP") => return Kind::Picture,
            Some(b"WAVE") => return Kind::Sound,
            Some(b"AVI ") => return Kind::Video,
            _ => {}
        }
    }
    if head.get(4..8) == Some(b"ftyp") {
        return match head.get(8..12) {
            Some(b"M4A " | b"M4B ") => Kind::Sound,
            // Pictures that murmur cannot read.
            Some(b"heic" | b"heix" | b"mif1" | b"msf1" | b"avif" | b"avis") => Kind::Other,
            _ => Kind::Video,
        };
    }
    if !crate::text::is_text(head) {
        return Kind::Other;
    }
    if is(&["md", "markdown"]) {
        Kind::Markdown
    } else if is(&["csv", "tsv"]) {
        Kind::Table
    } else {
        language(name).map_or(Kind::Text, Kind::Code)
    }
}
