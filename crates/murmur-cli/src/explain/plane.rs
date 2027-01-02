//! The connection to Plane, where tasks are kept.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "plane.account_unknown",
        "You have no account in Plane with this name. It was disconnected, or has another name.",
        &["Run `murmur plane accounts` to see them."],
    ),
    entry(
        "plane.address",
        "The address is not that of a Plane server.",
        &["Type the address that you open Plane with, such as https://plane.example.com."],
    ),
    entry(
        "plane.broken",
        "An answer of Plane makes no sense to murmur.",
        &[
            "Try again.",
            "If it repeats, report it with the version of Plane.",
        ],
    ),
    entry(
        "plane.certificate",
        "This machine does not trust the certificate of the server.",
        &[
            "If it is from your own authority, install that authority on this machine.",
            "Otherwise check that the address is right.",
        ],
    ),
    entry(
        "plane.certificate_file",
        "The file with the certificate cannot be read. It has to be in PEM form.",
        &["Choose the certificate of the authority, not a key."],
    ),
    entry(
        "plane.conflict",
        "The change contradicts something that Plane already has.",
        &["Look at it in Plane. If it is wrong, change it there."],
    ),
    entry(
        "plane.forbidden",
        "The account of the key may not do this in Plane.",
        &["Make it a member of the project, not a guest."],
    ),
    entry(
        "plane.input",
        "Something in the request cannot be sent to Plane. The message says what.",
        &["Correct it. Then try again."],
    ),
    entry(
        "plane.insecure",
        "The address begins with http://, and everybody on the way could read the key.",
        &[
            "Use https://.",
            "Or use the address of the server in your tailnet.",
        ],
    ),
    entry(
        "plane.key",
        "Plane does not accept the key. It is wrong, expired or was deleted.",
        &[
            "Make a new one in Plane, under Profile settings, Personal access tokens.",
            "Give it to murmur with `murmur plane key`, or in Settings, \"Tasks and Plane\".",
        ],
    ),
    entry(
        "plane.key_away",
        "This room is connected to Plane, and no machine that has the key was on yet. Until version 0.8 the key was only on some of your machines. Now all of them have it, as soon as they meet one that does.",
        &[
            "Turn on the machine on which you connected Plane. The key comes by itself.",
            "Or type the key once with `murmur plane connect`. It then goes to all your machines.",
        ],
    ),
    entry(
        "plane.key_form",
        "This does not look like a key of Plane.",
        &[
            "Make a new one in Plane, under Profile settings, Personal access tokens. Copy all of it.",
        ],
    ),
    entry(
        "plane.key_lost",
        "A machine that had the key of Plane is not yours any more. It may still have a copy, and murmur cannot take that back. With it somebody can read and change your tasks.",
        &[
            "Make a new key in Plane and delete the old one there.",
            "Give it to murmur once, with `murmur plane key`. All your machines get it.",
        ],
    ),
    entry(
        "plane.name_taken",
        "Another one of your accounts in Plane has this name.",
        &["Choose another name, or rename that one with `murmur plane rename`."],
    ),
    entry(
        "plane.no_key",
        "No machine that is on now has the key of Plane for this room.",
        &[
            "Turn on a machine that has it. `murmur plane` shows which ones do.",
            "Or type the key once with `murmur plane connect`. It then goes to all your machines.",
        ],
    ),
    entry(
        "plane.no_projects",
        "The key opens no project where murmur could work. Its account is in none, or only a guest.",
        &[
            "In Plane, open the settings of the project, then Members.",
            "Add the account of the key there as Member.",
        ],
    ),
    entry(
        "plane.not_connected",
        "This room is not connected to Plane.",
        &[
            "Run `murmur plane connect` in a terminal, or connect it in Settings, \"Tasks and Plane\".",
            "Both explain each step.",
        ],
    ),
    entry(
        "plane.not_found",
        "Plane does not have this any more, or the account cannot see it.",
        &["Look in Plane whether it is still there, and whether the account is in the project."],
    ),
    entry(
        "plane.not_plane",
        "A server answers at this address, but it is not Plane.",
        &[
            "Open the address in a browser. It has to show Plane.",
            "Check the port and the path.",
        ],
    ),
    entry(
        "plane.only_v2",
        "This Plane has only a newer interface, which this version of murmur cannot use.",
        &["Run `murmur update`."],
    ),
    entry(
        "plane.open_projects",
        "Some projects are public in the workspace. The account of the key can see that they exist. It can also join them in Plane's own pages.",
        &["If agents do not need a project, make it private in its settings in Plane."],
    ),
    entry(
        "plane.other_account",
        "The new key belongs to another account than the one that it should be for. A new key replaces the old one of the same account only, so that it stays clear who wrote the tasks.",
        &[
            "Sign in to Plane as that account, and make the key there.",
            "Or connect this one as a further account, with `murmur plane connect`.",
        ],
    ),
    entry(
        "plane.own_account",
        "Until version 0.8, murmur did not connect with your own account before you confirmed it. Now your own account is the usual way.",
        &[
            "Run `murmur update` on all your machines, and connect again.",
            "For more separation, make a second account for murmur in Plane, and use its key.",
        ],
    ),
    entry(
        "plane.project",
        "This project does not belong to this room. Each agent only reaches the one that you chose for it.",
        &[
            "Add it with `murmur plane projects`, or give it to an agent with `murmur room project <agent@machine>`.",
        ],
    ),
    entry(
        "plane.state",
        "The project in Plane lacks a state that a task needs next. Plane sorts the states of a project into groups: Backlog is Later here, Unstarted is To do, Started is In work, Completed is Done and Cancelled is Cancelled.",
        &[
            "Add a state of that group to the project in Plane. Then run `murmur tasks refresh`.",
            "Do it again afterwards. Nothing was changed until then.",
        ],
    ),
    entry(
        "plane.project_archived",
        "A project of this room is in Plane's archive, where nobody can change its tasks. What agents did there waits.",
        &["Restore it in Plane, or take it from its agents."],
    ),
    entry(
        "plane.project_gone",
        "Plane has no such project for murmur any more. It was deleted, or it is private and the account of the key was taken out of it.",
        &[
            "If it still exists, add the account of the key to it in Plane.",
            "Otherwise take it from its agents, with `murmur room project <agent@machine> none`.",
        ],
    ),
    entry(
        "plane.project_guest",
        "The account of the key is only a guest in the project, and guests cannot change tasks.",
        &[
            "In Plane, open the settings of the project, then Members.",
            "Make the account a Member.",
        ],
    ),
    entry(
        "plane.project_left",
        "The account of the key is not in the project, so it cannot see the tasks there.",
        &[
            "In Plane, open the settings of the project, then Members.",
            "Add the account of the key as Member.",
        ],
    ),
    entry(
        "plane.rate_limit",
        "There were too many requests with this key. Plane allows 60 a minute, for all programs together.",
        &[
            "Wait. murmur goes on by itself.",
            "If it repeats, use a key that no other program uses.",
        ],
    ),
    entry(
        "plane.redirect",
        "The server sends to another address. murmur never sends the key on to one.",
        &["If that address is right, connect with it instead."],
    ),
    entry(
        "plane.rejected",
        "Plane did not accept the change. The message has its reason.",
        &["Correct what it names. Then try again."],
    ),
    entry(
        "plane.server",
        "The server of Plane has a problem of its own.",
        &[
            "Try again later.",
            "If it repeats, look at the logs of the server.",
        ],
    ),
    entry(
        "plane.timeout",
        "The server of Plane did not answer in time.",
        &[
            "Try again.",
            "If it repeats, look at the load of the server.",
        ],
    ),
    entry(
        "plane.too_large",
        "An answer of Plane is larger than murmur reads.",
        &["Shorten the long text in Plane, such as a description."],
    ),
    entry(
        "plane.too_old",
        "This version of Plane is too old for murmur.",
        &["Update Plane on its server."],
    ),
    entry(
        "plane.unreachable",
        "The server of Plane cannot be reached from this machine. What agents do to tasks waits and is sent later.",
        &[
            "Open the address of Plane in a browser on this machine.",
            "Check that the server runs, and that this machine is on the right network.",
        ],
    ),
    entry(
        "plane.unsupported",
        "This version of Plane has no way to do this for programs.",
        &["Do it in Plane itself."],
    ),
    entry(
        "plane.unsure",
        "The answer of Plane was lost, so nobody knows whether the change was made. murmur did not send it twice.",
        &["Look in Plane before you repeat it."],
    ),
    entry(
        "plane.workspace",
        "The key does not open this workspace. Either there is none with this name, or the account is not a member of it.",
        &[
            "The name is in the address of Plane, after the server.",
            "Add the account to the workspace.",
        ],
    ),
    entry(
        "plane.wide",
        "The key opens more projects than your agents use. Agents do not reach those, but everybody who gets the key does.",
        &[
            "Take the account of the key out of the projects that agents do not need.",
            "Or use an account of its own for murmur. `murmur docs plane` shows how.",
        ],
    ),
];
