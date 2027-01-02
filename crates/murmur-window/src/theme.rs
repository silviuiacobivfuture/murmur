//! Colours, type and spacing. Everything on screen takes its look from here.

use eframe::egui::{self, Color32, FontFamily, FontId};

/// How round the tone of what is pressed is, a quoted code or field, what waits,
/// and a dialog.
pub const RADIUS: u8 = 10;
pub const ROUND: u8 = 14;
pub const DIALOG: u8 = 24;
pub const GAP: f32 = 8.0;
/// Height of buttons and fields where there is room. `control` gives the one to
/// use.
pub const CONTROL: f32 = 36.0;
/// Height of everything that can be pressed on a small window, as on a phone.
const TOUCH: f32 = 44.0;
/// Below this width a window is small.
const SMALL_WINDOW: f32 = 600.0;
/// Room for a short word before what it is about, such as "Why".
pub const LABEL: f32 = 40.0;
/// Below this width the navigation is at the bottom, and dialogs come from there.
pub const NARROW_WINDOW: f32 = 900.0;
/// The widest that a view gets.
pub const FRAME: f32 = 1360.0;
/// The widest a column gets, so that its lines stay readable.
pub const WIDEST: f32 = 860.0;
/// The widest that a text gets, for the same reason.
pub const TEXT: f32 = 760.0;

/// Icons in badges and small lines.
pub const ICON_SMALL: f32 = 15.0;
/// Icons in controls and texts.
pub const ICON: f32 = 16.0;
/// Icons in lists.
pub const ICON_LIST: f32 = 20.0;
/// Icons at the title of a card.
pub const ICON_CARD: f32 = 20.0;

/// Text sizes: of a view, of a page or dialog, of a part, of texts, and of what
/// is said about them. Nothing is smaller.
pub const TITLE: f32 = 26.0;
pub const PAGE: f32 = 21.0;
pub const HEADING: f32 = 17.0;
pub const BODY: f32 = 15.0;
pub const SMALL: f32 = 13.0;
/// How far apart the lines of a text of the size `BODY` are.
pub const LINE: f32 = 21.0;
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
    /// Around a box to tick, which nothing else shows.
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
    pub guest: Color32,
    /// The lead of a room, whoever it belongs to.
    pub lead: Color32,
    /// A room of somebody else that the Human may use for a time.
    pub shared: Color32,
    /// Each agent has one of these, see `murmur_proto::pick_hue`. Never one that means
    /// that something waits, failed or is done, nor that of the Human.
    pub agents: [Color32; murmur_proto::HUES as usize],
    pub tool: Color32,
}

/// What a colour means. The meaning is always also given as an icon or a word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Plain,
    Accent,
    Good,
    Warn,
    Bad,
    /// An agent works now.
    Agent,
    /// It comes from another person.
    Guest,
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
}

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// Far enough from each other and from what the other colours mean, also for most people
/// who see fewer colours. The page has the same in `style/theme.css`.
pub(crate) const AGENTS_DARK: [Color32; murmur_proto::HUES as usize] = [
    rgb(0xff6a14),
    rgb(0xa89c5d),
    rgb(0xcae28d),
    rgb(0x20f3c9),
    rgb(0x31aec4),
    rgb(0x998af9),
    rgb(0xf8bdff),
    rgb(0xdd78b1),
];
pub(crate) const AGENTS_LIGHT: [Color32; murmur_proto::HUES as usize] = [
    rgb(0x331400),
    rgb(0x5d5228),
    rgb(0x003333),
    rgb(0x176d82),
    rgb(0x0000ad),
    rgb(0x1f0033),
    rgb(0xab00d6),
    rgb(0x99005c),
];

const DARK: Palette = Palette {
    page: rgb(0x131418),
    side: rgb(0x0f1013),
    card: rgb(0x1c1e24),
    raised: rgb(0x262930),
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
    guest: rgb(0xf09ac8),
    lead: rgb(0xf7ec5a),
    shared: rgb(0xc4a5f7),
    agents: AGENTS_DARK,
    tool: rgb(0xb3b8c3),
};

const LIGHT: Palette = Palette {
    page: rgb(0xf7f7f9),
    side: rgb(0xf0f1f4),
    card: rgb(0xffffff),
    raised: rgb(0xeceef2),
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
    guest: rgb(0xa32a6d),
    lead: rgb(0x504600),
    shared: rgb(0x6b2fc0),
    agents: AGENTS_LIGHT,
    tool: rgb(0x474d59),
};

impl Palette {
    pub fn of(ui: &egui::Ui) -> Self {
        crate::herdr::look::palette(ui.visuals())
            .unwrap_or_else(|| Self::pick(ui.visuals().dark_mode))
    }

    pub(crate) fn pick(dark: bool) -> Self {
        if dark { DARK } else { LIGHT }
    }

    pub fn tone(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Plain => self.soft,
            Tone::Accent => self.accent,
            Tone::Good => self.good,
            Tone::Warn => self.warn,
            Tone::Bad => self.bad,
            Tone::Agent => self.agent,
            Tone::Guest => self.guest,
        }
    }

    pub fn actor(&self, actor: Actor) -> Color32 {
        match actor {
            Actor::Human => self.human,
            Actor::Agent | Actor::Subagent => self.agent,
            Actor::Guest => self.guest,
            Actor::Peer | Actor::Tool => self.tool,
        }
    }
}

/// Whether the window is as small as a phone.
pub fn is_small(ui: &egui::Ui) -> bool {
    small(ui.ctx())
}

/// The same where nothing is drawn.
pub(crate) fn small(ctx: &egui::Context) -> bool {
    width(ctx) < SMALL_WINDOW
}

/// Whether the navigation is at the bottom.
pub fn is_narrow(ctx: &egui::Context) -> bool {
    width(ctx) < NARROW_WINDOW
}

fn own_width() -> egui::Id {
    egui::Id::unique("width of the view")
}

/// How much room a view has: the width of the window, or of the pane that it is in.
pub fn width(ctx: &egui::Context) -> f32 {
    let own = ctx.data(|data| data.get_temp(own_width()));
    own.unwrap_or_else(|| ctx.content_rect().width())
}

/// Lets what is drawn from now on fit a pane, or the window again. Returns what was.
pub(crate) fn set_width(ctx: &egui::Context, width: Option<f32>) -> Option<f32> {
    ctx.data_mut(|data| {
        let before = data.get_temp(own_width());
        match width {
            Some(width) => {
                data.insert_temp(own_width(), width);
            }
            None => {
                data.remove::<f32>(own_width());
            }
        }
        before
    })
}

/// The size of a text that is written. A finger covers more of it.
pub fn written(ui: &egui::Ui) -> f32 {
    if is_small(ui) { 16.0 } else { BODY }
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
pub use style::{ALWAYS, SANS, apply, fit, fonts, install};

#[cfg(test)]
mod apart;
#[cfg(test)]
mod contrast;
