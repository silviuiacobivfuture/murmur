//! Whether everything can be read and found, wherever it is shown.

use super::*;

fn luminance(color: Color32) -> f32 {
    let [r, g, b, _] = egui::Rgba::from(color).to_array();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

const ACTORS: [Actor; 6] = [
    Actor::Human,
    Actor::Agent,
    Actor::Peer,
    Actor::Guest,
    Actor::Subagent,
    Actor::Tool,
];
const TONES: [Tone; 6] = [
    Tone::Plain,
    Tone::Accent,
    Tone::Good,
    Tone::Warn,
    Tone::Bad,
    Tone::Agent,
];

impl Palette {
    /// All that something can lie on.
    fn grounds(&self) -> [Color32; 5] {
        [self.page, self.side, self.card, self.raised, self.selected]
    }
}

#[test]
fn a_main_action_stays_readable_under_the_pointer() {
    use crate::kit::{INK_HOVERED, INK_PRESSED};
    for p in [DARK, LIGHT] {
        for left in [1.0, INK_HOVERED, INK_PRESSED] {
            let ratio = contrast(p.on_ink, p.page.lerp_to_gamma(p.ink, left));
            assert!(ratio >= 4.5, "the word on {left} of the ink: {ratio}");
        }
    }
}

#[test]
fn numbers_on_the_navigation_are_readable() {
    for p in [DARK, LIGHT] {
        for fill in [p.accent, p.warn] {
            assert!(contrast(p.on_accent, fill) >= 4.5, "{fill:?}");
        }
    }
}

/// 3 is what the eye needs to find where to press or write.
#[test]
fn boxes_to_tick_and_the_ring_can_be_seen_wherever_they_are() {
    for p in [DARK, LIGHT] {
        for background in p.grounds() {
            for edge in [p.border, p.accent, p.bad] {
                let ratio = contrast(edge, background);
                assert!(ratio >= 3.0, "{edge:?} on {background:?}: {ratio}");
            }
        }
    }
}

#[test]
fn everybody_has_a_readable_colour_and_other_humans_one_of_their_own() {
    for p in [DARK, LIGHT] {
        for actor in ACTORS {
            let color = p.actor(actor);
            for background in p.grounds() {
                let ratio = contrast(color, background);
                assert!(ratio >= 4.5, "{actor:?} on {background:?}: {ratio}");
            }
        }
        let guest = p.actor(Actor::Guest);
        let others = ACTORS.into_iter().filter(|actor| *actor != Actor::Guest);
        assert!(
            !others
                .map(|actor| p.actor(actor))
                .any(|other| other == guest)
        );
        assert_ne!(p.actor(Actor::Human), p.actor(Actor::Agent));
    }
}

#[test]
fn whose_something_is_can_be_read_and_told_apart() {
    use crate::looks::Whose;
    for p in [DARK, LIGHT] {
        let all = Whose::ALL.map(|whose| whose.color(&p));
        for (index, color) in all.iter().enumerate() {
            let own_ground = p.page.lerp_to_gamma(*color, 0.07);
            for background in p.grounds().into_iter().chain([own_ground]) {
                let ratio = contrast(*color, background);
                assert!(ratio >= 4.5, "{color:?} on {background:?}: {ratio}");
            }
            assert!(!all[..index].contains(color), "{color:?} is used twice");
            // Amber says that something needs the Human.
            assert_ne!(*color, p.warn);
        }
    }
}

/// The sign and the name are always beside the colour, for whoever cannot see it.
#[test]
fn each_agent_has_a_readable_colour_that_means_nothing_else() {
    for p in [DARK, LIGHT] {
        let taken = [
            p.good, p.warn, p.bad, p.human, p.accent, p.text, p.soft, p.faint,
        ];
        for (index, color) in p.agents.iter().enumerate() {
            let own_ground = p.page.lerp_to_gamma(*color, 0.07);
            for background in p.grounds().into_iter().chain([own_ground]) {
                let ratio = contrast(*color, background);
                assert!(ratio >= 4.5, "{color:?} on {background:?}: {ratio}");
            }
            assert!(!p.agents[..index].contains(color), "{color:?} is twice");
            assert!(!taken.contains(color), "{color:?} means something else");
        }
    }
}

#[test]
fn the_page_has_the_same_colours_for_agents() {
    let page = include_str!("../../../murmur-web/page/style/theme.css");
    for agents in [AGENTS_DARK, AGENTS_LIGHT] {
        let hex = |color: &Color32| {
            let [r, g, b, _] = color.to_array();
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        let all: Vec<_> = agents.iter().enumerate().collect();
        let all = all
            .iter()
            .map(|(n, color)| format!("--hue-{n}: {};", hex(color)));
        let all = all.collect::<Vec<_>>().join(" ");
        assert!(page.contains(&all), "{all}");
    }
}

/// The meaning is always given as an icon or a word as well.
#[test]
fn tones_differ() {
    for p in [DARK, LIGHT] {
        let all = TONES.map(|tone| p.tone(tone));
        for (index, color) in all.iter().enumerate() {
            assert!(!all[..index].contains(color), "{color:?} is used twice");
        }
    }
}

#[test]
fn all_text_is_readable_on_every_background() {
    for p in [DARK, LIGHT] {
        for background in p.grounds() {
            let words = [p.text, p.soft, p.faint];
            for text in words.into_iter().chain(TONES.map(|tone| p.tone(tone))) {
                let ratio = contrast(text, background);
                assert!(ratio >= 4.5, "{text:?} on {background:?}: {ratio}");
            }
        }
        assert!(contrast(p.on_accent, p.accent) >= 4.5);
    }
}
