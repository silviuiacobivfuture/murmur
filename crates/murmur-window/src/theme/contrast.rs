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

const ACTORS: [Actor; 7] = [
    Actor::Human,
    Actor::Agent,
    Actor::Peer,
    Actor::Guest,
    Actor::Subagent,
    Actor::Tool,
    Actor::Failed,
];
const WASHES: [Tone; 4] = [Tone::Accent, Tone::Good, Tone::Warn, Tone::Bad];

/// Everything that is written or drawn on a notice.
#[test]
fn notices_are_readable() {
    for p in [DARK, LIGHT] {
        for wash in WASHES {
            let (notice, edge) = p.notice(p.tone(wash));
            for fill in [p.wash(wash), notice] {
                for text in [p.text, p.soft, p.faint] {
                    let ratio = contrast(text, fill);
                    assert!(ratio >= 4.5, "{text:?} on the wash of {wash:?}: {ratio}");
                }
            }
            assert!(contrast(p.tone(wash), notice) >= 4.5);
            // What it is about is told by its mark and words.
            assert!(contrast(edge, p.page) >= 2.0, "the edge of {wash:?}");
        }
    }
}

#[test]
fn buttons_stay_readable_under_the_pointer() {
    use crate::kit::{HOVERED, INK_HOVERED, INK_PRESSED, PRESSED};
    for p in [DARK, LIGHT] {
        let mixed = [0.0, HOVERED, PRESSED];
        for (fill, word) in [
            (p.page, p.text),
            (p.card, p.text),
            (p.raised, p.text),
            (p.bad, p.on_accent),
        ] {
            for share in mixed {
                let ratio = contrast(word, fill.lerp_to_gamma(p.text, share));
                assert!(ratio >= 4.5, "{word:?} on {fill:?} with {share}: {ratio}");
            }
        }
        for (ink, word) in [(p.ink, p.on_ink), (p.takeover, p.card)] {
            for left in [1.0, INK_HOVERED, INK_PRESSED] {
                let ratio = contrast(word, p.card.lerp_to_gamma(ink, left));
                // It fades for as long as the pointer is there.
                let least = if left == 1.0 { 4.5 } else { 3.0 };
                assert!(ratio >= least, "{word:?} on {left} of {ink:?}: {ratio}");
            }
        }
        assert!(contrast(p.side, p.warn) >= 4.5, "the number on a view");
    }
}

/// 3 is what the eye needs to find where to press or write.
#[test]
fn controls_can_be_seen_wherever_they_are() {
    for p in [DARK, LIGHT] {
        let around = [
            p.page,
            p.card,
            p.raised,
            p.wash(Tone::Warn),
            p.wash(Tone::Bad),
        ];
        for background in around {
            for edge in [p.border, p.accent, p.bad] {
                let ratio = contrast(edge, background);
                assert!(ratio >= 3.0, "{edge:?} on {background:?}: {ratio}");
            }
        }
    }
}

#[test]
fn takeovers_are_readable_and_look_like_nothing_else() {
    for p in [DARK, LIGHT] {
        let wash = p.tint(p.takeover);
        for text in [p.text, p.soft, p.takeover] {
            let ratio = contrast(text, wash);
            assert!(ratio >= 4.5, "{text:?} on a takeover: {ratio}");
        }
        for background in [p.page, p.card, p.raised] {
            assert!(contrast(p.takeover, background) >= 4.5, "{background:?}");
        }
        for other in [p.accent, p.good, p.warn, p.bad] {
            assert_ne!(p.takeover, other);
        }
    }
}

#[test]
fn different_versions_are_readable_and_look_like_nothing_else() {
    for p in [DARK, LIGHT] {
        let (notice, _) = p.notice(p.update);
        for text in [p.text, p.soft, p.faint, p.update, p.good, p.bad] {
            let ratio = contrast(text, notice);
            assert!(ratio >= 4.5, "{text:?} on different versions: {ratio}");
        }
        for other in [p.accent, p.good, p.warn, p.bad, p.takeover] {
            assert_ne!(p.update, other);
        }
    }
}

#[test]
fn everybody_has_a_readable_colour_of_their_own() {
    for p in [DARK, LIGHT] {
        for actor in ACTORS {
            let color = p.actor(actor);
            for background in [p.page, p.side, p.card, p.raised, p.selected, p.tint(color)] {
                let ratio = contrast(color, background);
                assert!(ratio >= 4.5, "{actor:?} on {background:?}: {ratio}");
            }
        }
        let of = |actor| p.actor(actor);
        let all = [
            Actor::Human,
            Actor::Agent,
            Actor::Peer,
            Actor::Guest,
            Actor::Failed,
        ]
        .map(of);
        for (index, color) in all.iter().enumerate() {
            assert!(!all[..index].contains(color), "{color:?} is used twice");
        }
    }
}

#[test]
fn all_text_is_readable_on_every_background() {
    for p in [DARK, LIGHT] {
        for background in [p.page, p.side, p.card, p.raised, p.selected] {
            for text in [p.text, p.soft, p.faint, p.accent, p.good, p.warn, p.bad] {
                let ratio = contrast(text, background);
                assert!(ratio >= 4.5, "{text:?} on {background:?}: {ratio}");
            }
        }
        for tone in [Tone::Accent, Tone::Good, Tone::Warn, Tone::Bad] {
            assert!(contrast(p.tone(tone), p.wash(tone)) >= 4.5, "{tone:?}");
        }
        assert!(contrast(p.on_accent, p.accent) >= 4.5);
    }
}
