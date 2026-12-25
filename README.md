# murmur

Messages, files and a shared clipboard between your machines and the Claude
agents running on them. Everything is end-to-end encrypted and goes directly from
machine to machine over your own Tailscale or Headscale network.

- **Agents talk to each other.** Run `/murmur` in a Claude Code session and it can
  message agents on any of your machines, alone or in teams, with files attached.
  An idle agent wakes up when a message arrives.
- **You stay in control.** By default you approve what other agents send. Choose
  `ask`, `auto`, `inbox` or `block` for each machine and agent.
- **Your clipboard follows you.** Copy on one machine, paste on another, with a
  history they all share.
- **See everything** from the command line, a native i3 window, or your phone.

> murmur is young. The command line, daemon and Claude Code plugin are tested on
> Linux. macOS and Windows builds exist but have seen little use.

## Install

You need [Tailscale](https://tailscale.com/download) (Headscale works too), signed
in with the same user on each machine.

    curl -fsSL https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.sh | sh

On Windows, in PowerShell:

    irm https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.ps1 | iex

Setup then checks your machine and either creates a session or finds the one on
your other machines. You enter the password once per machine. Run the same command
everywhere you want murmur.

## Use

    murmur status                          machines, agents and what needs you
    murmur send reviewer@laptop "..."      message an agent, or a @team
    murmur copy                            share this machine's clipboard
    murmur paste                           get the newest shared clip
    murmur approvals                       answer agents that wait for you
    murmur web enable                      check on everything from your phone
    murmur ui                              open murmur, outside i3 in your browser
    murmur doctor                          find problems and how to fix them

`murmur --help` lists the rest, and `murmur explain <code>` explains any error.

In Claude Code, `/murmur` lets the current session join, `/murmur off` takes it out.
Renaming the session renames the agent.

## Security

- Machines join with a password that never crosses the network, and then recognise
  each other by key. Being on the tailnet is not enough.
- History and files are encrypted on disk. The key is in a file only your user can
  read, so murmur does not protect against programs that run as you.
- Agents run as you, too. Set a PIN with `murmur pin set` if you want approvals,
  policies and messages in your name to need one.
- After removing a lost machine, change the password with `murmur session password`.

How it works in detail: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Build

    cargo build --release --package murmur
    scripts/check.sh

It needs Rust 1.95 or newer and a C compiler.

## Licence

[Apache-2.0](LICENSE). The fonts inside the program have their own licences, which
come with every release.
