//! What can be done after Ctrl+B.

use super::{Mode, actions::Act, tree::Cut};
use crate::view::View;

/// A key after Ctrl+B: its group, its name, what it does in words, and that.
/// Those without an action stand for several keys.
pub struct Command {
    pub group: &'static str,
    pub keys: &'static str,
    pub text: &'static str,
    pub act: Option<Act>,
}

const fn key(
    group: &'static str,
    keys: &'static str,
    text: &'static str,
    act: Option<Act>,
) -> Command {
    Command {
        group,
        keys,
        text,
        act,
    }
}

const GLOBAL: &str = "global";
const NAVIGATION: &str = "navigation";
const VIEWS: &str = "views";
const TABS: &str = "workspaces / tabs";
const PANES: &str = "panes";

pub static COMMANDS: [Command; 32] = [
    key(GLOBAL, "?", "keybinds", Some(Act::Keys)),
    key(GLOBAL, "s", "settings", Some(Act::Settings)),
    key(GLOBAL, "q", "exit: back to murmur", Some(Act::Detach)),
    key(GLOBAL, "shift+r", "reload", Some(Act::Reload)),
    key(GLOBAL, "o", "open what waits for you", Some(Act::Waiting)),
    key(GLOBAL, "b", "toggle sidebar", Some(Act::Sidebar)),
    key(
        NAVIGATION,
        "w",
        "workspace navigation",
        Some(Act::Enter(Mode::Navigate)),
    ),
    key(NAVIGATION, "g", "goto", Some(Act::Goto)),
    key(
        VIEWS,
        "a",
        "find anything: each view, agent, room and action",
        Some(Act::Find),
    ),
    key(VIEWS, "m", "choose a view", Some(Act::Views)),
    key(VIEWS, "i", "the Inbox", Some(Act::View(View::Home))),
    key(TABS, "shift+n", "new workspace", Some(Act::NewSpace)),
    key(
        TABS,
        "shift+w",
        "rename workspace",
        Some(Act::RenameSpace(None)),
    ),
    key(
        TABS,
        "shift+d",
        "close workspace",
        Some(Act::CloseSpace(None)),
    ),
    key(TABS, "c", "new tab", Some(Act::NewTab)),
    key(TABS, "shift+t", "rename tab", Some(Act::RenameTab(None))),
    key(TABS, "p", "previous tab", Some(Act::StepTab(false))),
    key(TABS, "n", "next tab", Some(Act::StepTab(true))),
    key(TABS, "1..9", "switch to tab", None),
    key(TABS, "shift+x", "close tab", Some(Act::CloseTab(None))),
    key(
        PANES,
        "v",
        "split right",
        Some(Act::Split(Cut::Right, None)),
    ),
    key(PANES, "-", "split down", Some(Act::Split(Cut::Down, None))),
    key(PANES, "h/j/k/l", "focus left, down, up, right", None),
    key(PANES, "shift+h/j/k/l", "swap left, down, up, right", None),
    key(PANES, "tab", "next pane", Some(Act::Cycle(true))),
    key(PANES, "shift+tab", "previous pane", Some(Act::Cycle(false))),
    key(PANES, "z", "zoom", Some(Act::Zoom(None))),
    key(PANES, "r", "resize mode", Some(Act::Enter(Mode::Resize))),
    key(
        PANES,
        "[",
        "copy mode: scroll with keys",
        Some(Act::Enter(Mode::Copy)),
    ),
    key(PANES, "shift+p", "rename pane", Some(Act::RenamePane(None))),
    key(PANES, "x", "close pane", Some(Act::ClosePane(None))),
    key(
        PANES,
        "e",
        "open the page of the agent",
        Some(Act::Page(None)),
    ),
];
