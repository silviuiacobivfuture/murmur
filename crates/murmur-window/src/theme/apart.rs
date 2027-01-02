//! Whether the colours of agents can be told from each other, and from those that mean
//! something, also by somebody who does not see red or green.

use super::*;

/// 2 is the smallest difference that the eye sees, and 10 is clear at a glance.
const CLEAR: f64 = 12.0;
/// With a colour blindness fewer colours are left. The sign and the name are there too.
const SEEN: f64 = 8.0;
const SEEN_FROM_STATES: f64 = 5.0;

type Three = [f64; 3];

/// What is left of red, green and blue without the cones for red, and for green, after
/// Machado, Oliveira and Fernandes (2009).
const NO_RED: [Three; 3] = [
    [0.152286, 1.052583, -0.204868],
    [0.114503, 0.786281, 0.099216],
    [-0.003882, -0.048116, 1.051998],
];
const NO_GREEN: [Three; 3] = [
    [0.367322, 0.860646, -0.227968],
    [0.280085, 0.672501, 0.047413],
    [-0.011820, 0.042940, 0.968881],
];

fn times(rows: &[Three; 3], [r, g, b]: Three) -> Three {
    rows.map(|row| row[0] * r + row[1] * g + row[2] * b)
}

/// The colour in CIE Lab, from linear red, green and blue.
fn lab(linear: Three) -> Three {
    let [x, y, z] = times(
        &[
            [0.4124, 0.3576, 0.1805],
            [0.2126, 0.7152, 0.0722],
            [0.0193, 0.1192, 0.9505],
        ],
        linear.map(|part| part.clamp(0.0, 1.0)),
    );
    let root = |part: f64| match part > 0.008856 {
        true => part.cbrt(),
        false => 7.787 * part + 16.0 / 116.0,
    };
    let (x, y, z) = (root(x / 0.95047), root(y), root(z / 1.08883));
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// How far two colours are from each other for the eye: CIEDE2000.
fn distance([l1, a1, b1]: Three, [l2, a2, b2]: Three) -> f64 {
    let bend = |chroma: f64| (chroma.powi(7) / (chroma.powi(7) + 25_f64.powi(7))).sqrt();
    let wide = 1.5 - 0.5 * bend((a1.hypot(b1) + a2.hypot(b2)) / 2.0);
    let (a1, a2) = (a1 * wide, a2 * wide);
    let (c1, c2) = (a1.hypot(b1), a2.hypot(b2));
    let (h1, h2) = (
        b1.atan2(a1).to_degrees().rem_euclid(360.0),
        b2.atan2(a2).to_degrees().rem_euclid(360.0),
    );
    // The short way round the circle.
    let turn = match c1 * c2 == 0.0 {
        true => 0.0,
        false => (h2 - h1 + 180.0).rem_euclid(360.0) - 180.0,
    };
    let (light, chroma, hue) = ((l1 + l2) / 2.0, (c1 + c2) / 2.0, h1 + turn / 2.0);
    let cos = |times: f64, more: f64| (times * hue + more).to_radians().cos();
    let t = 1.0 - 0.17 * cos(1.0, -30.0) + 0.24 * cos(2.0, 0.0) + 0.32 * cos(3.0, 6.0)
        - 0.20 * cos(4.0, -63.0);
    let middle = (light - 50.0).powi(2);
    let d_light = (l2 - l1) / (1.0 + 0.015 * middle / (20.0 + middle).sqrt());
    let d_chroma = (c2 - c1) / (1.0 + 0.045 * chroma);
    let d_hue =
        2.0 * (c1 * c2).sqrt() * (turn / 2.0).to_radians().sin() / (1.0 + 0.015 * chroma * t);
    let blue = (-((hue.rem_euclid(360.0) - 275.0) / 25.0).powi(2)).exp();
    let twist = -2.0 * bend(chroma) * (60.0 * blue).to_radians().sin();
    (d_light.powi(2) + d_chroma.powi(2) + d_hue.powi(2) + twist * d_chroma * d_hue).sqrt()
}

/// As everybody sees it, without red, and without green.
fn views(color: Color32) -> [Three; 3] {
    let [r, g, b, _] = eframe::egui::Rgba::from(color).to_array().map(f64::from);
    let linear = [r, g, b];
    [linear, times(&NO_RED, linear), times(&NO_GREEN, linear)].map(lab)
}

fn are_apart(one: Color32, other: Color32, seen: f64) {
    let (a, b) = (views(one), views(other));
    for (view, least) in [CLEAR, seen, seen].into_iter().enumerate() {
        let far = distance(a[view], b[view]);
        assert!(far >= least, "{one:?} and {other:?} in view {view}: {far}");
    }
}

/// Pairs from the paper of Sharma, Wu and Dalal (2005), which shows where others were wrong.
#[test]
fn the_distance_is_calculated_as_in_the_standard() {
    for (one, other, far) in [
        ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
        ([50.0, 2.5, 0.0], [73.0, 25.0, -18.0], 27.1492),
        (
            [22.7233, 20.0904, -46.6940],
            [23.0331, 14.9730, -42.5619],
            2.0373,
        ),
    ] {
        assert!((distance(one, other) - far).abs() < 0.001, "{one:?}");
        assert!((distance(other, one) - far).abs() < 0.001, "{other:?}");
    }
}

#[test]
fn no_two_agents_have_colours_that_look_alike() {
    for agents in [AGENTS_DARK, AGENTS_LIGHT] {
        for (index, color) in agents.iter().enumerate() {
            for other in &agents[..index] {
                are_apart(*color, *other, SEEN);
            }
        }
    }
}

#[test]
fn no_agent_has_a_colour_like_one_that_means_something() {
    for p in [DARK, LIGHT] {
        for state in [p.human, p.good, p.warn, p.bad, p.tool, p.text] {
            for color in p.agents {
                are_apart(color, state, SEEN_FROM_STATES);
            }
        }
    }
}
