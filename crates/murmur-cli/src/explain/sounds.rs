//! Sounds.

use super::{Explanation, entry};

const DOCTOR: &str = "Run `murmur doctor` on that machine.";
const WHERE: &str = "Run `murmur sounds`. It shows which machine plays now, and why.";

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "sound.failed",
        "The program that plays the sounds started, but it reported an error.",
        &[
            "Check that another program can play a sound on that machine.",
            DOCTOR,
        ],
    ),
    entry(
        "sound.muted",
        "The sound of the computer is off, or its volume is 0. Another machine plays the sounds of murmur.",
        &["Turn the sound of the computer on.", WHERE],
    ),
    entry(
        "sound.no_output",
        "The computer has no speakers or headphones that it knows. Another machine plays the sounds of murmur.",
        &["Connect speakers or headphones.", WHERE],
    ),
    entry(
        "sound.no_player",
        "No program on this computer can play a sound file. On Linux, murmur uses pw-play, paplay, aplay or play.",
        &[
            "Install one of them. Your system has it in a package such as pipewire, pulseaudio-utils or alsa-utils.",
            "Or do nothing. Another machine plays the sounds.",
        ],
    ),
    entry(
        "sound.none",
        "The machine did not play the sound, or it did not answer in time.",
        &[DOCTOR, WHERE],
    ),
    entry(
        "sound.off",
        "MURMUR_SILENT is set, so murmur plays nothing on this computer.",
        &[
            "Remove it from the environment of murmur.",
            "Restart murmur with `murmur service restart`.",
        ],
    ),
    entry(
        "sound.volume",
        "The volume of murmur is 0 on this machine. So this machine plays no sounds, and another one does.",
        &["Run `murmur sounds volume 60`."],
    ),
];
