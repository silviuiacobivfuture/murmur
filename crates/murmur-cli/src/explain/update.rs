//! `murmur update` and `murmur uninstall`.

use super::{Explanation, entry};

const AGAIN: &str = "Try again.";
const DOCTOR: &str = "Run `murmur doctor`, which checks every layer and names one fix per problem.";
const REPORT: &str = "If it repeats, report it with the output of `murmur doctor`.";
const RESTART: &str = "Run `murmur service restart`.";

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "uninstall.files",
        "The folder with murmur's data could not be deleted completely.",
        &[
            "Check who owns the folder and what it allows.",
            "Run `murmur uninstall` again.",
        ],
    ),
    entry(
        "uninstall.running",
        "The service is gone, but another murmur still runs, which would write its files again. The program and the data are still there.",
        &[
            "Stop `murmur daemon` in the terminal where it runs.",
            "Run `murmur uninstall` again.",
        ],
    ),
    entry(
        "update.address",
        "murmur downloads releases only over HTTPS. The configured address, or one the server redirected to, is something else.",
        &["Use an address that starts with https://.", REPORT],
    ),
    entry(
        "update.archive",
        "The download is genuine, but the program could not be taken out of it. Nothing was changed.",
        &[AGAIN, REPORT],
    ),
    entry(
        "update.build_folder",
        "This murmur runs from a cargo build folder, where the next build would overwrite an update.",
        &[
            "Rebuild it from newer sources.",
            "Or install a release and run `murmur update` from there.",
        ],
    ),
    entry(
        "update.busy",
        "Another update or rollback is running. Two at once could damage the installation.",
        &["Wait for it to finish. Then run `murmur --version`."],
    ),
    entry(
        "update.checksum",
        "The downloaded file is not the one that was signed. Usually the download is damaged. murmur did not unpack or run it.",
        &[AGAIN, REPORT],
    ),
    entry(
        "update.disk_full",
        "There is not enough space for the new version. The installed one is unchanged.",
        &["Free some space. Then run the command again."],
    ),
    entry(
        "update.downgrade",
        "The release offered as the latest is older than the installed version. murmur refuses this, since an old release can bring back security problems that were fixed.",
        &[
            "Keep the version you have.",
            "If you do want the older one, name it: `murmur update --version <version>`.",
        ],
    ),
    entry(
        "update.download",
        "A file of the release could not be fetched. Nothing was changed.",
        &[
            "Check the internet connection. Then try again.",
            "If you use a proxy, check that HTTPS_PROXY is set.",
        ],
    ),
    entry(
        "update.start",
        "A daemon got the order to update, but could not start the update. The error names the reason.",
        &["Run `murmur update` in a terminal on that machine."],
    ),
    entry(
        "update.silent",
        "A daemon started an update that never said how it ended.",
        &["Run `murmur update` in a terminal on that machine."],
    ),
    entry(
        "agent.not_restartable",
        "murmur can restart only a Claude that it started itself.",
        &[
            "Start agents with `murmur claude` instead of `claude`. It takes the same options.",
            "If one runs already, end it. Then run `murmur claude --continue` in the same folder.",
        ],
    ),
    entry(
        "update.io",
        "A file in the program's folder could not be read or written. The error names it and the reason.",
        &["Check the folder and the disk. Then try again."],
    ),
    entry(
        "update.malformed",
        "The release is signed with the right key, but this version of murmur does not understand its form.",
        &["Install the release with its install script.", REPORT],
    ),
    entry(
        "update.managed",
        "A package manager installed murmur. It would undo a change made by murmur itself, or fail because of it.",
        &["Update murmur with the package manager named in the error."],
    ),
    entry(
        "update.no_build",
        "There is no ready-made program for this system. Builds exist for Linux with glibc and macOS, both on x86_64 and arm64, and for Windows on x86_64.",
        &["Build murmur from source."],
    ),
    entry(
        "update.no_previous",
        "murmur keeps one previous version beside the program, and there is none. It appears after the first update.",
        &["Choose a version instead: `murmur update --version <version>`."],
    ),
    entry(
        "update.not_configured",
        "This murmur was built without the address of the releases or the key that signs them, so it cannot check an update.",
        &[
            "Install a published release.",
            "If you built it yourself, rebuild it from newer sources.",
        ],
    ),
    entry(
        "update.not_found",
        "The server has no such release, or a file is missing from it. A new release can take a few minutes to be complete.",
        &[
            "Check the version on the releases page.",
            "Try again later.",
        ],
    ),
    entry(
        "update.not_runnable",
        "The program did not start, or reported another version than expected, so it was not installed. The system may be too old for it.",
        &[
            "Keep the version you have.",
            "Report it with your system's name and version.",
        ],
    ),
    entry(
        "update.read_only",
        "murmur may not write to the folder it is installed in. It belongs to another user or is read-only.",
        &[
            "Run the install script, which installs to a folder of your own.",
            "Then remove the old copy, so that only one is on your PATH.",
        ],
    ),
    entry(
        "update.restore",
        "The new version did not work, and the old one could not be put back. The old one is still there, next to the program, with the ending .previous.",
        &["Rename the previous version as the error shows.", RESTART],
    ),
    entry(
        "update.service_down",
        "The program named in the error is in place, but its service does not answer.",
        &[RESTART, DOCTOR],
    ),
    entry(
        "update.signature",
        "The release is not signed by murmur's key. It may be damaged or forged, so it was not unpacked or run.",
        &["Keep the version you have and try again later.", REPORT],
    ),
    entry(
        "update.too_large",
        "A file is larger than any genuine one would be, so murmur stopped using it.",
        &[AGAIN, REPORT],
    ),
    entry(
        "update.unhealthy",
        "The new version was installed but its service did not answer, so murmur put the old version back. It is running again.",
        &[
            "Nothing more is needed now.",
            "Report it, so that the next version works.",
        ],
    ),
    entry(
        "update.version",
        "The text is not a version. Versions have three numbers, such as 0.2.0.",
        &["Run the command again with a version from the releases page."],
    ),
    entry(
        "update.waits",
        "The new version runs, but a part of it could not be brought in order on this machine, or it waits for you. What worked before still works.",
        &[
            "Run `murmur machines`, which says for each machine what waits and why.",
            "Run `murmur doctor --fix`, which runs the steps again that did not work.",
        ],
    ),
    entry(
        "update.wrong_version",
        "The download has a genuine signature, but for another version than the one requested. It was not unpacked or run.",
        &["Keep the version you have and try again later.", REPORT],
    ),
];
