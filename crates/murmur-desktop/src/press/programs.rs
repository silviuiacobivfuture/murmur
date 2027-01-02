//! What kind of program a window belongs to. It decides which keys copy and paste there.

/// A kind of program, as far as its keys for copy and paste differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Ctrl+C would stop the program in it. It takes only text.
    Terminal,
    /// As [`Kind::Terminal`], but with Ctrl+Insert and Shift+Insert. On X11 that pastes what
    /// was marked. On Windows, the usual terminals are of this kind.
    OldTerminal,
    /// An editor where Ctrl+V does something else, and Shift+Insert pastes.
    Editor,
    /// A file manager. Ctrl+C there does nothing but copy.
    Files,
    /// It takes only text, and its keys are the usual ones.
    TextOnly,
    /// As [`Kind::Other`], but one paste gives only the first of several files.
    OneFile,
    /// It shows another computer, which reads what is on the clipboard only when it wants it.
    Remote,
    /// Moonlight. What is pressed there goes to another computer, which has keys of its own.
    Stream,
    Other,
}

impl Kind {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Terminal | Self::OldTerminal)
    }

    /// Whether nothing useful comes of files there. Some programs paste their addresses.
    pub fn takes_only_text(self) -> bool {
        self.is_terminal() || matches!(self, Self::Editor | Self::TextOnly)
    }

    /// Whether it pastes what was marked, and not what was copied.
    pub fn pastes_marked(self) -> bool {
        matches!(self, Self::OldTerminal | Self::Editor)
    }
}

const TERMINALS: &[&str] = &[
    "alacritty",
    "blackbox",
    "co.zeit.hyper",
    "com.apple.terminal",
    "com.github.wez.wezterm",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "com.raggesilver.blackbox",
    "com.system76.cosmicterm",
    "contour",
    "cool-retro-term",
    "cosmic-term",
    "deepin-terminal",
    "dev.warp.warp",
    "dev.warp.warp-stable",
    "foot",
    "footclient",
    "ghostty",
    "gnome-terminal",
    "gnome-terminal-server",
    "guake",
    "hyper",
    "io.elementary.terminal",
    "kgx",
    "kitty",
    "konsole",
    "lxterminal",
    "mate-terminal",
    "net.kovidgoyal.kitty",
    "org.alacritty",
    "org.contourterminal.contour",
    "org.gnome.console",
    "org.gnome.ptyxis",
    "org.gnome.terminal",
    "org.kde.konsole",
    "org.kde.yakuake",
    "org.tabby",
    "org.wezfurlong.wezterm",
    "ptyxis",
    "qterminal",
    "rio",
    "sakura",
    "st",
    "st-256color",
    "tabby",
    "terminator",
    "termite",
    "tilda",
    "tilix",
    "warp",
    "wezterm",
    "wezterm-gui",
    "xfce4-terminal",
    "yakuake",
];

const OLD_TERMINALS: &[&str] = &[
    "aterm",
    "eterm",
    "mlterm",
    "rxvt",
    "urxvt",
    "uxterm",
    "xterm",
    // Windows: the classes of their windows, and the names of the programs.
    "cascadia_hosting_window_class",
    "conemu",
    "conemu64",
    "consolewindowclass",
    "mintty",
    "putty",
    "virtualconsoleclass",
    "windowsterminal",
];

const EDITORS: &[&str] = &["emacs", "gvim"];

const FILES: &[&str] = &[
    "caja",
    "com.apple.finder",
    "com.system76.cosmicfiles",
    "cosmic-files",
    "dolphin",
    "explorer",
    "io.elementary.files",
    "nautilus",
    "nemo",
    "org.gnome.nautilus",
    "org.kde.dolphin",
    "org.kde.krusader",
    "org.xfce.thunar",
    "pcmanfm",
    "pcmanfm-qt",
    "peony",
    "spacefm",
    "thunar",
];

/// Not VS Code and others with a list of files, which takes them.
const TEXT_ONLY: &[&str] = &[
    "featherpad",
    "gedit",
    "kate",
    "kwrite",
    "mousepad",
    "notepad",
    "notepad++",
    "org.gnome.gedit",
    "org.gnome.texteditor",
    "org.kde.kate",
    "org.kde.kwrite",
    "pluma",
    "sublime_text",
    "xed",
];

/// Firefox and its relatives on Linux. Seen with Firefox on X11, with files of any program.
#[cfg(target_os = "linux")]
const ONE_FILE: &[&str] = &[
    "firefox",
    "firefox-developer-edition",
    "firefox-esr",
    "firefox-nightly",
    "firefoxdeveloperedition",
    "floorp",
    "icecat",
    "librewolf",
    "org.mozilla.firefox",
    "org.mozilla.thunderbird",
    "thunderbird",
    "waterfox",
    "zen",
    "zen-browser",
];
#[cfg(not(target_os = "linux"))]
const ONE_FILE: &[&str] = &[];

const REMOTE: &[&str] = &[
    "anydesk",
    "com.parsecgaming.parsec",
    "gnome-boxes",
    "gnome-connections",
    "krdc",
    "looking-glass-client",
    "nxplayer",
    "nxplayer.bin",
    "org.gnome.boxes",
    "org.gnome.connections",
    "org.kde.krdc",
    "org.remmina.remmina",
    "parsecd",
    "remmina",
    "remote-viewer",
    "rustdesk",
    "virt-manager",
    "virt-viewer",
    "virtualbox machine",
    "virtualboxvm",
    "vmware",
    "vncviewer",
    "wlfreerdp",
    "xfreerdp",
];

const STREAM: &[&str] = &[
    "com.moonlight-stream.moonlight",
    "com.moonlight_stream.moonlight",
    "moonlight",
    "moonlight-qt",
];

/// By the names that the program gives its window.
pub(super) fn kind<'a>(names: impl IntoIterator<Item = &'a str>) -> Kind {
    let lists = [
        (OLD_TERMINALS, Kind::OldTerminal),
        (TERMINALS, Kind::Terminal),
        (EDITORS, Kind::Editor),
        (FILES, Kind::Files),
        (TEXT_ONLY, Kind::TextOnly),
        (ONE_FILE, Kind::OneFile),
        (REMOTE, Kind::Remote),
        (STREAM, Kind::Stream),
    ];
    let names: Vec<_> = names.into_iter().map(str::to_ascii_lowercase).collect();
    let is_in = |list: &[&str]| names.iter().any(|name| list.contains(&name.as_str()));
    let found = lists.into_iter().find(|(list, _)| is_in(list));
    found.map_or(Kind::Other, |(_, kind)| kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_is_never_taken_for_a_program_where_ctrl_c_copies() {
        for (names, expected) in [
            (["xterm", "XTerm"], Kind::OldTerminal),
            (["urxvt", "URxvt"], Kind::OldTerminal),
            (["Alacritty", "Alacritty"], Kind::Terminal),
            (["gnome-terminal-server", "Gnome-terminal"], Kind::Terminal),
            // A terminal with a name of its own keeps its class.
            (["notes", "kitty"], Kind::Terminal),
            (["thunar", "Thunar"], Kind::Files),
            (["org.gnome.Nautilus", "org.gnome.Nautilus"], Kind::Files),
            // A file manager in a terminal is a terminal.
            (["nautilus", "XTerm"], Kind::OldTerminal),
            (["emacs", "Emacs"], Kind::Editor),
            (["com.apple.Terminal", "Terminal"], Kind::Terminal),
            (["com.apple.finder", "Finder"], Kind::Files),
            (["ConsoleWindowClass", "cmd"], Kind::OldTerminal),
            (["CabinetWClass", "explorer"], Kind::Files),
            (["Notepad", "Notepad"], Kind::TextOnly),
            (["kate", "org.kde.kate"], Kind::TextOnly),
            (["moonlight", "Moonlight"], Kind::Stream),
            (["", "com.moonlight_stream.Moonlight"], Kind::Stream),
            (["code", "Code"], Kind::Other),
            (["", ""], Kind::Other),
        ] {
            assert_eq!(kind(names), expected, "{names:?}");
        }
        let firefox = match cfg!(target_os = "linux") {
            true => Kind::OneFile,
            false => Kind::Other,
        };
        assert_eq!(kind(["Navigator", "firefox"]), firefox);
    }
}
