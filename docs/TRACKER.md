# murmur tracker

Every request, with its current state. Updated in the same change as the work.

Done = built and tested. Partial = some of it is built and tested.
In progress = being built now.
Designed = specified in `ARCHITECTURE.md`, not built. Blocked = waiting on
something named in the notes.

## Foundation

| # | Request | State | Notes |
|---|---|---|---|
| 1 | Rust, one binary, both receiver and server | Done | `crates/murmur` |
| 2 | Works with any Headscale or Tailscale server | Done | Uses only the local `tailscale` client |
| 3 | Auto-discover my machines | Done | Two real machines found each other in 3 s |
| 4 | End-to-end encryption, direct between machines | Done | Tested between the same two machines |
| 5 | Encrypted history on disk | Done | |
| 6 | Real time and highly optimised | Partial | Between two real machines: message wakes an agent in 5 to 8 ms (median), files reach about 75 % of the speed of plain SSH. Files that are not being read no longer hold up messages (after 0.1.0). Disk writes are combined. A full history of 100,000 entries opens in under 1 s |
| 7 | Files up to 400 lines, enforced | Done | `scripts/check.sh` |
| 8 | Clear interfaces, concise errors, consistency | Done | One error form; `murmur explain` covers every code, enforced by a test |
| 9 | Test thoroughly for silly mistakes | Partial | An independent review found 18 numbered defects, 11 of them serious. All are fixed, and the two-machine test passes with the fixed build. 470 tests. On a disk filled to the last byte, new messages and files are refused with a clear error, nothing saved is lost, and it works again once there is space |

## Sessions, machines and agents

| # | Request | State | Notes |
|---|---|---|---|
| 10 | First machine creates a named session and password | Done | `murmur setup` |
| 11 | Other machines detect the session and join | Done | `murmur setup` or `murmur join`; joining took 0.15 s |
| 12 | Enter the password once per machine | Done | The password is never stored |
| 13 | Survive restarts, configurable autostart | Partial | Tested across daemon restarts; the login service itself has not been run here. Interrupted setup recovers, and a machine that restarts right after joining finds its way back |
| 14 | Machines and agents kept separate | Done | |
| 15 | Onboarding gaps and reconciliation | Done | Offline queues, resumed transfers, removals and relaying are tested |
| 16 | Teams: agents in several teams, across machines | Done | Command line, window and phone page |

## Claude integration

| # | Request | State | Notes |
|---|---|---|---|
| 17 | `/murmur` adds a Claude instance to the swarm | Done | Tested with a live Claude Code session, including waking it while idle |
| 18 | Hooks, skill and instructions, easy to install | Done | `murmur plugin install`, also offered by setup |
| 19 | Current MCP (2026-07-28), with older clients | Done | "MCP 2.0" is not an official name |
| 20 | CLI for agents to send messages and data | Done | |
| 21 | Binary attachments | Done | 200 MB arrived intact between two machines |
| 22 | Approval per agent and per machine, safe default | Done | `ask` by default; asking and approving tested live |

## Interfaces

| # | Request | State | Notes |
|---|---|---|---|
| 23 | Interactive CLI, with a view for every feature | Done | |
| 24 | Native i3 window, same on every machine | Partial | Built, with rendered screenshots; not yet used on a real i3 desktop |
| 25 | Shared clipboard with history | Partial | Text, images and up to 256 files at once; no folders. The system clipboard is not yet tested on a real desktop |
| 26 | Four-key hotkeys, no conflicts, custom option | Partial | i3 only so far. `V` pastes the newest clip; the history is in the window (`M`). The defaults clash with Moonlight, so setup shows that and accepts other keys |
| 27 | System notifications | Partial | Built for all three systems; not yet seen on a real desktop |
| 28 | Cursor badge, with fallbacks | Partial | Built; not yet seen on a real desktop |
| 29 | Direct messages to any agent from the window | Partial | Built; see 24 |
| 30 | Team management in the interfaces | Done | Command line, window and phone page |
| 31 | Mobile page, status first | Partial | Built and tested in a browser; not yet on a real phone |
| 32 | Clear guidance when stuck (`doctor`, `explain`) | Partial | `doctor` and `explain` are done, and `murmur pin reset` recovers from a forgotten PIN |

## Delivery

| # | Request | State | Notes |
|---|---|---|---|
| 33 | Linux, macOS and Windows | Done | All tests pass in CI on Linux (x86_64 and arm64), macOS and Windows |
| 34 | Install with `curl` | Done | Version 0.1.0 installed from the published release on Linux, with its checksum and signature checked. The macOS and Windows installers are tested in CI, not yet with the published release |
| 35 | `murmur update` | Done | Tested on Linux: a running 0.0.9 with a session updated to the published 0.1.0, kept its data, and went back |
| 36 | Repository, CI and releases | Done | Version 0.1.0 is on GitHub Releases for five systems, signed, with a record of where it was built |
| 37 | This tracker | Done | |
| 38 | Agents named after their Claude session, following renames | Done | Tested live |
| 39 | Rename any machine, from any machine | Done | |
| 40 | Same controls on every machine | Done | |
| 41 | Installation checks requirements and explains problems | Done | `murmur doctor`, setup and the install scripts |
| 42 | A barrier so agents cannot approve or act as me | Partial | Optional PIN works and its review findings are fixed. Without a PIN, any program running as you can act as you |
| 43 | Clean up automatically, with a limit on messages per agent | Done | Keeps the newest 1,000 messages per agent and 1,000 clips, 1 GiB in all and 10 GiB of files. Nothing under 8 days old is deleted. `murmur storage` |
| 44 | No memory leaks, low use, long sessions | Partial | Two daemons at rest take 0.1 % of a core and 190,000 requests added nothing. Tested with every push, and for 30 minutes every night. A run of several days on real machines is left |

## Suggested, not agreed

- Collect several clips, texts and files mixed, and paste them as one set. Most
  programs accept either text or files, so a mixed set needs rules for each.
