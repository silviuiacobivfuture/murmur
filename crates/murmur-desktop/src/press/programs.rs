//! What kind of program a window belongs to. It decides which keys copy and paste there.

/// A kind of program, as far as its keys for copy and paste differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Ctrl+C would stop the program in it. It takes only text.
    Terminal,
    /// As [`Kind::Terminal`], but it pastes only with Shift+Insert, and what was marked.
    OldTerminal,
    /// An editor where Ctrl+V does something else, and Shift+Insert pastes.
    Editor,
    /// A file manager. Ctrl+C there does nothing but copy.
    Files,
    Other,
}

impl Kind {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Terminal | Self::OldTerminal)
    }

    /// Whether it pastes what was marked, and not what was copied.
    pub fn pastes_marked(self) -> bool {
        matches!(self, Self::OldTerminal | Self::Editor)
    }
}

const TERMINALS: &[&str] = &[
    "alacritty",
    "blackbox",
    "com.mitchellh.ghostty",
    "com.raggesilver.blackbox",
    "com.system76.cosmicterm",
    "contour",
    "cool-retro-term",
    "cosmic-term",
    "deepin-terminal",
    "dev.warp.warp",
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
    "org.contourterminal.contour",
    "org.gnome.console",
    "org.gnome.ptyxis",
    "org.gnome.terminal",
    "org.kde.konsole",
    "org.kde.yakuake",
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
    "xfce4-terminal",
    "yakuake",
];

const OLD_TERMINALS: &[&str] = &[
    "aterm", "eterm", "mlterm", "rxvt", "urxvt", "uxterm", "xterm",
];

const EDITORS: &[&str] = &["emacs", "gvim"];

const FILES: &[&str] = &[
    "caja",
    "com.system76.cosmicfiles",
    "cosmic-files",
    "dolphin",
    "io.elementary.files",
    "nautilus",
    "nemo",
    "org.gnome.nautilus",
    "org.kde.dolphin",
    "org.kde.krusader",
    "pcmanfm",
    "pcmanfm-qt",
    "peony",
    "spacefm",
    "thunar",
];

/// By the names that the program gives its window.
pub(super) fn kind<'a>(names: impl IntoIterator<Item = &'a str>) -> Kind {
    let lists = [
        (OLD_TERMINALS, Kind::OldTerminal),
        (TERMINALS, Kind::Terminal),
        (EDITORS, Kind::Editor),
        (FILES, Kind::Files),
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
            (["Navigator", "firefox"], Kind::Other),
            (["", ""], Kind::Other),
        ] {
            assert_eq!(kind(names), expected, "{names:?}");
        }
    }
}
