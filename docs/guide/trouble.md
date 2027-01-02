# When something does not work

Start here when murmur does not do what you expect. The first command repairs most problems. The
other parts of this page are for single problems.

1. Open a terminal on the computer that has the problem.
2. Type this and press Enter:

```
murmur fix
```

3. Read each question. To allow the change, type `y`.
4. Do what the list at the end tells you, on the computer that it names.
5. Run `murmur fix` again, until it shows "Everything works."

`murmur fix` checks everything and repairs what it can. It asks before each change.

- To open a terminal on a Mac: press Cmd+Space, type `terminal`, press Enter.
- To open a terminal on Windows: press the Windows key, type `powershell`, press Enter.
- To open a terminal on Linux: open the program with the name Terminal or Console.
- If you see "command not found": close the terminal and open a new one. If that does not help,
  install murmur again. This keeps your rooms and settings.

`murmur doctor` only looks, and shows every check. It changes nothing.

Every error has a code. `murmur explain` tells you more about it:

```
$ murmur explain tailnet.shields_up
tailnet.shields_up
Tailscale's "shields up" setting blocks all incoming connections, so other
machines cannot reach murmur here.

What to do:
  1. Run `tailscale set --shields-up=false`, or `murmur doctor --fix`.
```

In the window and on the page, "More about this" below an error shows the same.

## There are no agents, or Claude does not know /murmur

A machine shows no agent until you type `/murmur` in Claude Code on it.

1. On that machine, run `murmur fix`. If necessary, it adds murmur to Claude Code.
2. Close Claude Code and start it again with `claude`.
3. Type `/murmur` in it. The agent now appears in `murmur status` and in the window.

If this does not help, put the plugin in again. Then do steps 2 and 3 again:

```
murmur plugin remove
murmur plugin install
```

## Copy and paste do nothing

Your machine can have other keys than this guide names. Do these steps on both machines:

1. Run `murmur hotkeys` to see the keys. If there are none, run `murmur hotkeys install`.
2. Run `murmur hotkeys test` and press each key. It says which keys reach murmur, and what to do
   for the others.
3. Copy something. Run `murmur copy` in a terminal here, and `murmur paste` on the other machine.
4. Run `murmur doctor`.

During a stream, Moonlight takes the keys with Ctrl+Alt+Shift. Use those with Super+Alt+Shift, and
set "Capture system keyboard shortcuts" to on in Moonlight. `murmur docs clipboard` tells you more
about each step.

## The machines do not see each other

1. Run `tailscale status` on both machines. Both must be in the list and online.
2. Run `murmur net` on both. It shows if they are on the net of the room.
3. Run `murmur fix` on both.
4. If the other machine has another Tailscale user, setup cannot find it. Give its address:
   `murmur join --through <address>`.

On a Mac, its own firewall can block murmur although Tailscale works. `murmur fix` lets murmur
through, and nothing else. After an update, you may have to do this again.

## Each computer has its own room

This happens when setup created a room on both computers. `murmur fix` tells you when a computer is
alone in its room. Keep one room, here with the name `home`. On the computer that is not in it:

1. Run `murmur join home` and type the murmur password of the other machine.
2. If you do not need the other room any more, here `spare`, run `murmur --room spare leave`.
   **This deletes the history of that room on this machine.**

## Tailscale is missing or not logged in

Run `murmur setup`. If the machine is in a room already, run `murmur fix`. Both offer to install
Tailscale, to start it and to log in. They show each command and ask first. If you say no, run the
command yourself. `murmur setup` waits for that, and goes on by itself.

**To see what setup met,** open the log and look for "Setup:". It names each state with its cause and
what to do, also from before murmur ran.

- **The private server does not answer:** open its address in a browser on this machine. If the
  browser shows a warning, the certificate of the server is wrong.
- **The login page shows a command:** the person who runs the Headscale server must type it there.
- **"Tailscale does not allow this account to do that":** on Linux, only root and one account, the
  operator, can change networks. `sudo tailscale set --operator=$USER` makes you the operator of
  the network in use. Programs that run as you can then change Tailscale too, and so can agents.
- **macOS shows no connection after the installation:** open the Tailscale app. Allow its system
  extension and its VPN configuration.
- **`tailnet.unreadable` on a Mac:** murmur up to 0.1.4 could not use the Tailscale app from the
  background. Run `murmur update`.

## A message waits until a machine has another version

The machines run different versions of murmur. `murmur machines` shows the version of each one.
`murmur update --everywhere` updates all of yours. If messages still wait:

- **A machine is away:** it updates when it is back. If it never comes back, remove it with
  `murmur machines remove <machine>`.
- **An update failed:** `murmur machines` shows the reason. The old version continues to run there.
  Run `murmur update` on that machine by hand.
- **You went back to an older version on one machine:** go back on the others too, with
  `murmur update --version <version>` on each. Or update that one machine again.
- **"was never released":** one machine runs a version that you built yourself. Install the same
  version on the others, or install a released version on that machine.
- **The machine belongs to somebody else:** ask them to run `murmur update`.

murmur keeps what waits, also when it restarts.

## The page does not open on my phone

```
murmur web status
```

`murmur web` alone shows the same, on each of your machines. The window and the page show it too, in
the settings below "Web page" and above the picture of the address.

**A blank page, or a page that loads without end, almost always means that the phone is not in your
tailnet at that moment.** The address of the page works only in the tailnet. A phone outside it gets
no answer, so the browser shows nothing. murmur sees which of your phones are connected, and tells
you before you try:

| murmur says | What to do |
|---|---|
| The phone is not connected to your tailnet | Open the Tailscale app on the phone and switch it on. Then load the page again. |
| No phone of yours is in the tailnet | Install the Tailscale app on the phone. Sign in with the same user as on the machine. |
| The phone is connected, but has not opened the page | Open the address on it. If it does not load, switch Tailscale off and on again on the phone. |
| This machine gets no answer from the page | Make sure that the machine that serves the page is on. Let TCP port 47801 in from the tailnet in its firewall. |
| murmur cannot tell | The tailnet does not say which devices are yours. Make sure yourself that Tailscale is on, on the phone. |

Phones switch Tailscale off again, for example to save power. To keep it connected:

- **iPhone and iPad:** in the Tailscale app, tap your picture and turn on "VPN On Demand".
- **Android:** in the settings of Android, turn on "Always-on VPN" for Tailscale.

murmur shows only your own phones and tablets, and only on your own machines. A Guest of a room
does not see them.

The address in your home network does not open the page, and this is correct. The page controls
all your machines, so it listens only in the tailnet.

If the page says "murmur did not start in this browser", it tells you why. Load it again. If that
does not help, update the browser of the phone.

If the phone is connected and still cannot reach the page:

1. Switch Tailscale off and on again, first on the phone, then on the machine.
2. On the phone, log out of Tailscale. Log in again with the same user and server. An old login can
   look connected but reach nothing.
3. Let the phone through the firewall of the machine. `murmur web` shows the port.

If the machine in the address is off, the browser shows its own error. Open the address of another
machine. `murmur web` on any machine shows all addresses, and why no machine serves the page. An agent
can tell you the address too.

## The page does not accept my password

- **"That is not the password of murmur":** the page asks for the password of murmur. The PIN of a room
  and the password of your computer do not work there.
- **"Wait":** somebody typed a wrong password too often. The page shows how long you must wait. All of
  your machines count together.
- **You do not know the password:** choose a new one on one of your machines. See `murmur docs login`.

## The page asks me to sign in again

A device signs out if you do not use it for 30 days. It also signs out if you end it on another
screen, or if you remove the machine on which it signed in. Type the password again.

If you did not do that, look at `murmur web devices`. Then change your password.

## I cannot open another machine by SSH

1. Run `murmur ssh laptop --check`. It shows what is missing, and what to do.
2. If no SSH server answers, turn it on there. `murmur docs ssh` has the steps for each system.
3. If the server answers but this machine cannot reach it, allow its port in the firewall there.
4. If the server refuses the key, look at the log of the SSH server there.

Each error has a code that starts with `ssh.`. `murmur explain` tells you more about it.

## An agent does not react

1. Run `murmur agents`. If the agent is not in the list, type `/murmur` in its Claude session.
2. Run `murmur approvals`. If a message waits for you, allow or deny it.
3. Look at the policy of the agent. With `inbox`, it reads messages only on its next turn.
4. If the agent is `offline`, its Claude is closed. Open the same Claude session again.
5. If murmur was updated while the agent ran, start a new Claude session.

If a message waits for an agent, the last line of its chat tells you why the agent does not answer.
It shows the cause, what it means, what you can do, and who waits. `murmur agents` shows the same.
When the agent works again, the line says "Answers again". "See the log" shows what happened before.

murmur says "Probably" if it is not sure. If nothing says why, the line is "Gives no sign".

## An agent stopped

The Inbox shows it at "Needs a look", and the chat shows the reason. It does not say "Idle".

- **The limit of the plan is reached:** wait until the limit ends, then press "Go on". murmur
  shows the end of the limit only if Claude Code says it.
- **Claude is signed out:** type `/login` in the window of the agent. Then write to it.
- **Another error of Claude Code:** press "Go on". If nothing happens after 30 seconds, murmur tells
  you to look at the window of the agent.

## A machine is gone

On the screen: open "Log". "Connections" says where the cause is, and "Machines" shows the last signs
of each machine. In the terminal:

1. Look at all your machines:

   ```
   murmur reach
   ```

   It shows which machine reaches which, how fast, and how busy each one is.
2. Ask for the cause. Use the name of your machine:

   ```
   murmur why desk
   ```

murmur compares what your machines saw last. It can say, for example, that the computer was switched
off, that its memory was full, or that only this machine has no connection. Below the cause you see
the facts. If they do not show a cause, murmur says that it does not know.

## I forgot the PIN

Wherever murmur asks for the PIN, press "Forgot the PIN?". Type your murmur password and a new
PIN. murmur then continues with what you wanted to do. Without the password, no machine of the room
can set a new PIN. In the room of another person, only that person can do this.

## I see no notifications

1. Run `murmur config`. If notifications are off, run `murmur config set notifications simple`.
2. Run `murmur notifications test`. It shows a sample of the boxes and of the progress card.
3. If the sample does not come, the command says why. `murmur notifications style system` uses the
   notifications of your desktop.
4. Run `murmur doctor`.

Requests always wait in `murmur approvals` too.

## I hear no sounds

1. Run `murmur sounds`. It shows which machine plays, and why the others do not.
2. Run `murmur sounds test` on that machine.
3. If you hear nothing, run `murmur doctor` there.
4. On a phone, touch the page once, and keep it in front.

## See what murmur did

murmur writes a log on each machine: when it started and stopped, connections, nets, files and
everything that failed.

On the screen, open "Log". It shows the events of all your machines together, with why and what to do.
See `murmur docs screens`. In the terminal, one command shows them in the order of time:

```
murmur logs
```

It asks for your murmur password each time. To see less, say what you look for:

```
murmur logs --level error --since 1h
murmur logs --machines desk --part files
murmur logs --text plan.txt
```

The last command shows all about one file, on the machine that sent it and on the one that got it.

- If a machine is off, `murmur logs` says so. You still see its warnings, errors, starts and stops,
  because each machine sends them to your other machines at once.
- If the clock of a machine is wrong, `murmur logs` says so, and corrects the times.
- A code in `[ ]` is the code of an error. `murmur explain` tells you more about it.
- The log has the names of files, rooms and machines. It never has the text of messages, what you
  copied, or a password.
- It also shows who wrote to whom and when, logins, updates, and agents that stopped.
- Other people in your rooms cannot read it, and their agents cannot read it.
- Each machine keeps at most 20 MB, and deletes full files after 14 days.

**Your agents can read the log.** Ask one of them, for example: "Why did the file not arrive?" Your
agents also know where the web page is, and which machines reach each other. Each reading is in the
log. To turn this off on all your machines, use Settings, "Agents", "Agents may read the log", or
type:

```
murmur logs --agents off
```

## Report a problem

Open an issue at https://github.com/silviuiacobivfuture/murmur/issues. Write the error, what you
did, and the output of `murmur doctor`. **Remove names and addresses that you do not want to
publish.**
