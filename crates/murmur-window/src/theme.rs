//! Colours, type and spacing. Everything on screen takes its look from here.

use eframe::egui::{self, Color32, FontFamily, FontId};

/// Corners of controls, of cards, and of dialogs.
pub const RADIUS: u8 = 8;
pub const ROUND: u8 = 12;
pub const DIALOG: u8 = 14;
pub const GAP: f32 = 8.0;
/// Height of buttons and fields where there is room. `control` gives the one to
/// use.
pub const CONTROL: f32 = 32.0;
/// Height of everything that can be pressed on a small window, as on a phone.
const TOUCH: f32 = 44.0;
/// Below this width a window is small.
const SMALL_WINDOW: f32 = 600.0;
/// Room for a short word before what it is about, such as "Why".
pub const LABEL: f32 = 40.0;
/// Below this width the navigation shows only icons.
const NARROW_WINDOW: f32 = 820.0;
/// The widest that a view gets.
pub const FRAME: f32 = 1360.0;
/// The widest a column gets, so that its lines stay readable.
pub const WIDEST: f32 = 860.0;
/// The widest that a text gets, for the same reason.
pub const TEXT: f32 = 760.0;

/// Icons in badges and small lines.
pub const ICON_SMALL: f32 = 14.0;
/// Icons in controls and texts.
pub const ICON: f32 = 16.0;
/// Icons in lists.
pub const ICON_LIST: f32 = 18.0;
/// Icons at the title of a card.
pub const ICON_CARD: f32 = 20.0;

/// Text sizes: of a view, of a name or dialog, of a part, of texts, and of what
/// is said about them.
pub const TITLE: f32 = 20.0;
pub const NAME: f32 = 16.0;
pub const HEADING: f32 = 15.0;
pub const BODY: f32 = 14.0;
pub const SMALL: f32 = 12.5;
pub const COUNT: f32 = 11.5;
/// How far apart the lines of a text of the size `BODY` are.
pub const LINE: f32 = 20.0;
/// The same for code of the size `SMALL`.
pub const MONO_LINE: f32 = 19.0;

#[derive(Clone, Copy)]
pub struct Palette {
    pub page: Color32,
    pub side: Color32,
    pub card: Color32,
    pub raised: Color32,
    pub selected: Color32,
    pub line: Color32,
    /// Around what can be pressed or written in. Clearer than `line`, because
    /// it alone shows where that is.
    pub border: Color32,
    pub text: Color32,
    pub soft: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    /// The main action, which is told by its strength and not by a colour.
    pub ink: Color32,
    pub on_ink: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
    pub human: Color32,
    pub agent: Color32,
    pub peer: Color32,
    pub guest: Color32,
    pub tool: Color32,
    /// Requests to move a role from one machine to another, and nothing else.
    pub takeover: Color32,
    /// Machines with different versions, and nothing else.
    pub update: Color32,
}

/// What a colour means. The meaning is always also given as an icon or a word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Plain,
    Accent,
    Good,
    Warn,
    Bad,
    /// Only for machines with different versions.
    Update,
}

/// Who did something. Not the same as a tone, which says how it is going. The
/// name is always written as well.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Actor {
    Human,
    /// The agent that is looked at.
    Agent,
    /// Another agent of the same Human.
    Peer,
    /// Another Human, or an agent of theirs.
    Guest,
    Subagent,
    Tool,
    #[allow(dead_code, reason = "for the view of an agent's work")]
    Failed,
}

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

const DARK: Palette = Palette {
    page: rgb(0x131418),
    side: rgb(0x0d0e11),
    card: rgb(0x1a1c21),
    raised: rgb(0x25282f),
    selected: rgb(0x2b2f38),
    line: rgb(0x282b33),
    border: rgb(0x757b88),
    text: rgb(0xeceef2),
    soft: rgb(0xb3b8c3),
    faint: rgb(0x989eab),
    accent: rgb(0x82aaf5),
    on_accent: rgb(0x0f1420),
    ink: rgb(0xe9ebf0),
    on_ink: rgb(0x15171b),
    good: rgb(0x7ccb97),
    warn: rgb(0xf0b254),
    bad: rgb(0xf58a8f),
    human: rgb(0x82aaf5),
    agent: rgb(0x5fc9c4),
    peer: rgb(0xc3a0f5),
    guest: rgb(0xf09ac8),
    tool: rgb(0xb3b8c3),
    takeover: rgb(0xd3ee6a),
    update: rgb(0x62cbea),
};

const LIGHT: Palette = Palette {
    page: rgb(0xf7f7f9),
    side: rgb(0xeeeff2),
    card: rgb(0xffffff),
    raised: rgb(0xeeeff3),
    selected: rgb(0xe3e6ec),
    line: rgb(0xdfe1e7),
    border: rgb(0x7b818d),
    text: rgb(0x16181d),
    soft: rgb(0x474d59),
    faint: rgb(0x5b626f),
    accent: rgb(0x2a5cc9),
    on_accent: rgb(0xffffff),
    ink: rgb(0x1b1e25),
    on_ink: rgb(0xffffff),
    good: rgb(0x1d6f42),
    warn: rgb(0x8a4b00),
    bad: rgb(0xb3263a),
    human: rgb(0x2a5cc9),
    agent: rgb(0x0b6b68),
    peer: rgb(0x6f3fb8),
    guest: rgb(0xa32a6d),
    tool: rgb(0x474d59),
    takeover: rgb(0x4f6b00),
    update: rgb(0x0a6379),
};

impl Palette {
    pub fn of(ui: &egui::Ui) -> Self {
        crate::herdr::look::palette(ui.visuals())
            .unwrap_or_else(|| Self::pick(ui.visuals().dark_mode))
    }

    fn pick(dark: bool) -> Self {
        if dark { DARK } else { LIGHT }
    }

    pub fn tone(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Plain => self.soft,
            Tone::Accent => self.accent,
            Tone::Good => self.good,
            Tone::Warn => self.warn,
            Tone::Bad => self.bad,
            Tone::Update => self.update,
        }
    }

    pub fn actor(&self, actor: Actor) -> Color32 {
        match actor {
            Actor::Human => self.human,
            Actor::Agent | Actor::Subagent => self.agent,
            Actor::Peer => self.peer,
            Actor::Guest => self.guest,
            Actor::Tool => self.tool,
            Actor::Failed => self.bad,
        }
    }

    /// A quiet background in the colour of a tone.
    pub fn wash(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Plain => self.raised,
            _ => self.tint(self.tone(tone)),
        }
    }

    /// A quiet background in any colour.
    pub fn tint(&self, color: Color32) -> Color32 {
        self.card.lerp_to_gamma(color, 0.12)
    }

    /// The same behind more than a word, with the colour of its edge.
    pub fn notice(&self, color: Color32) -> (Color32, Color32) {
        let mixed = |share| self.card.lerp_to_gamma(color, share);
        (mixed(0.07), mixed(0.55))
    }

    /// Something under the pointer, over what has no fill of its own.
    pub fn over(&self, share: f32) -> Color32 {
        self.text.gamma_multiply(share)
    }
}

/// Whether the window is as small as a phone.
pub fn is_small(ui: &egui::Ui) -> bool {
    small(ui.ctx())
}

fn small(ctx: &egui::Context) -> bool {
    ctx.content_rect().width() < SMALL_WINDOW
}

/// Whether there is no room for more than the icons of the navigation.
pub fn is_narrow(ctx: &egui::Context) -> bool {
    ctx.content_rect().width() < NARROW_WINDOW
}

/// The size of a text that is written. A finger covers more of it.
pub fn written(ui: &egui::Ui) -> f32 {
    if is_small(ui) { 16.0 } else { BODY }
}

/// Height of the status line, which holds a small button.
pub fn status(ctx: &egui::Context) -> f32 {
    if small(ctx) { TOUCH } else { 30.0 }
}

/// Height of buttons, fields and the lines that hold them.
pub fn control(ui: &egui::Ui) -> f32 {
    pressable(ui, CONTROL)
}

/// Height of something else that can be pressed.
pub fn pressable(ui: &egui::Ui, height: f32) -> f32 {
    if is_small(ui) {
        height.max(TOUCH)
    } else {
        height
    }
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("phosphor".into()))
}

mod style;
pub use style::{ALWAYS, apply, fonts, install};

#[cfg(test)]
mod contrast;
