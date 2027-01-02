"""macOS: one press copies, one press pastes, with the Finder, a browser and Terminal."""

import os
import subprocess
import time

import common
from common import WORK, check, say, until

murmur = common.Murmur()
murmur.keys()


def script(words):
    done = subprocess.run(["osascript", "-e", words], capture_output=True, text=True)
    if done.returncode:
        say(f"osascript: {done.stderr.strip()}")
    return done.stdout.strip()


def hotkey(code):
    script(f'tell application "System Events" to key code {code} '
           "using {control down, option down, command down}")


def copy_text():
    subprocess.run(["pbcopy"], input=b"first", check=True)


say(murmur.run("hotkeys").stdout)
works = murmur.listens(copy_text, lambda: hotkey(8))


def press(code):
    if works:
        hotkey(code)
    else:
        murmur.start({8: "copy", 9: "paste"}[code])


def finder(folder, name):
    if name:
        subprocess.run(["open", "-R", os.path.join(folder, name)], check=True)
    else:
        subprocess.run(["open", folder], check=True)
    time.sleep(2)
    script('tell application "Finder" to activate')
    time.sleep(2)
    return lambda: script('tell application "Finder" to close every window')


def paste():
    press(9)


field = common.Field(common.chrome())
common.text_and_files(murmur, field, lambda: press(8), paste, finder,
                      board=common.Board(["sh", "-c", "printf 'their own' | pbcopy"], ["pbpaste"]))

murmur.run("clip", "copy", "for the terminal")
out = os.path.join(WORK, "typed")
# A file, since not every computer of GitHub lets a script give orders to Terminal.
command = os.path.join(WORK, "typed.command")
with open(command, "w", encoding="utf-8") as file:
    file.write(f"#!/bin/sh\ncat > '{out}'\n")
os.chmod(command, 0o755)
subprocess.run(["open", "-a", "Terminal", command], check=True)
until("Terminal", lambda: os.path.exists(out))
time.sleep(3)
paste()
time.sleep(4)
script('tell application "System Events" to key code 36')
time.sleep(1)
got = open(out, encoding="utf-8").read() if os.path.exists(out) else None
check("a text arrives in Terminal", got == "for the terminal\n", repr(got))
murmur.log()
common.finish()
