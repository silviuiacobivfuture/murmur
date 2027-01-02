# Your password, and logging in

murmur has one password for you. It is the same for all your machines and rooms. A room has no
password of its own. It can have a PIN: see `murmur docs security`.

## When murmur asks for it

| What you do | What murmur asks for |
|---|---|
| Look at the state, copy and paste, say no | Nothing |
| Send a message, say yes, change a setting, start an agent | A login here, and the PIN if the room has one |
| Remove a machine or a person, invite somebody, set the first PIN or a forgotten one, change a net | The password, each time |
| Add a machine, or bring it into a room | The password |
| Take the password of other machines on this one | The password of this machine, and the other one |

You log in once after the computer starts. The login counts for one place:

- **A terminal:** until you close it, or do not use murmur there for 12 hours.
- **The window:** until the computer restarts, also if you close the window. After 30 days murmur
  asks again.
- **The page:** a phone on which you typed the password is logged in. In a room without a PIN, it cannot let more
  messages pass without your yes. To remove a machine or a person, you type the password there too. See
  `murmur docs screens`.

In a new terminal, murmur asks for the password when it needs you. If the room has a PIN, it then asks
for the PIN too. The PIN alone does not log you in, because any program can make a room with a PIN that
it knows.

```
murmur login
murmur logout
murmur logout --everywhere
```

You do not need the first command. If a login is missing, each command asks for it.

Without a login, everything goes on: your agents work, messages arrive, and questions wait.

On Windows, murmur cannot see safely in which terminal a command runs. Thus each command there that
needs you asks for the password, and then for the PIN if the room has one. The window asks once each
time that you open it from a terminal. murmur also refuses a Claude on Windows, and the programs that
it started.

In the window, each message "you are not logged in here" has the button "Log in". Type your murmur
password there, not the PIN of the room. Then the view loads by itself.

## Agents cannot log in

A Claude that you start in your terminal does not have your login. murmur asks the system which
programs started a command. If a Claude is one of them, only you can do it, in another terminal or in
the window. This is also true if the Claude opens a terminal of its own or changes its environment. A
program that a Claude left running is in no terminal of yours, so it has no login.

**What this cannot stop:** a program that runs as you can type into another terminal, read the
keyboard or change the files of murmur. The login stops agents that use murmur, and mistakes. It does
not stop a program that wants to attack you.

## In the window and on the page

Open Settings, "Password and machines". You find it with Ctrl+K too. There you can:

- choose or change the password, or replace one that you forgot
- stop a new password that somebody else chose
- see your machines, and remove one from all rooms
- find your other machines, and choose the rooms of this machine

The page has the same as the window. Only "Log out" is missing: a device stays signed in until you end
it. If something is wrong with the password, the Inbox shows it below "Needs a look".

## Add a machine

Install murmur there and run `murmur setup`. It finds your other machines and asks for the password.
Then you choose the rooms for this machine. To do the same later:

```
murmur login
murmur join home
```

If murmur finds no machine, name one or give its address:

```
murmur login --through 100.64.0.7 --machine laptop
```

If all machines of a room are off, the new machine comes in when one of them is on again. You have 24
hours for that.

## Change the password

```
murmur password
```

`murmur password change` does the same. Type the password of now, and then a new one with at least 10
characters. murmur refuses passwords that many people use. All your machines take the new one. If a
machine was off, it takes the new one when it is on again.

If you were only invited to a room so far, you have no password. The same command sets the first one.

## If you forgot the password

```
murmur password forgot
```

Choose a new password. It counts after 24 hours, and all your machines show that it waits. Leave
murmur running until then. If you did not do this, or if you remember the old password, stop it on any of
your machines:

```
murmur password stop
```

Each machine counts its own 24 hours, from the time when it hears of the new password. So a machine that
was off takes it later. Until then, use the old password there.

Nobody can take murmur from you in a minute at your open computer. Until the new password counts,
everything works as before.

## If somebody tries passwords

After four wrong passwords from one computer, each further one has to wait longer, up to 15 minutes. A
restart of murmur or of the computer does not change that.

After 10 wrong passwords or invitations within a day, all your machines show it, with the address of the
last one:

```
murmur status
murmur doctor
```

If the address is not one of your machines, take that computer off your network. If your password is
short, change it.

## If a machine is lost

```
murmur machines lost laptop
```

The machine leaves all your rooms, and is not yours any more. murmur also asks for a new password,
because somebody can try to guess the old one from the files of that machine. See `murmur docs backup`.

`murmur machines remove laptop --everywhere --stolen` does the same, but does not show first what only
that machine has. Without `--everywhere`, the machine leaves only one room.

## In a script

Add `--password-stdin` to a command. murmur then reads the password from the first line, and the PIN of
the room from the second one. This counts only for that command:

```
cat secret.txt | murmur send api@desk "Good morning" --password-stdin
```

For `murmur password`, the first line is the password of now, and the second one is the new one. For
`murmur login --through` on a machine that has a password, the first line is the password of this
machine. The second one is the password of the other machines.
**Warning:** everybody who can read the file can use murmur as you, also your agents.

## After an update from murmur 0.6

murmur asks nothing. The password of your room is now your murmur password. If your rooms had
different passwords, the one of the room with your page counts. The next login names that room.

- Your other rooms stay as they are. Machines with murmur 0.6 still join them with their old password,
  until you change your murmur password.
- If your machines had different passwords, `murmur status` tells you. On the machine with the wrong
  one, run `murmur login --through desk`. Type the password of that machine first, and then the
  password of `desk`. If you do not know the first one, run `murmur password forgot` there.
- A script that changes something needs `--password-stdin` now.
- You can go back to murmur 0.6. Your rooms and messages stay.
