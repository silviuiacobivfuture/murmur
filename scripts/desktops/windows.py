"""Windows: one press copies, one press pastes, with the Explorer, a browser and a console."""

import ctypes
import os
import subprocess
import time

import common
from common import WORK, check

murmur = common.Murmur()
murmur.keys()
user = ctypes.windll.user32
CONTROL, ALT, SHIFT, RETURN, UP = 0x11, 0x12, 0x10, 0x0D, 2


def keys(*codes):
    for code in codes:
        user.keybd_event(code, 0, 0, 0)
        time.sleep(0.02)
    for code in reversed(codes):
        user.keybd_event(code, 0, UP, 0)
        time.sleep(0.02)


def hotkey(letter):
    keys(CONTROL, ALT, SHIFT, ord(letter))


def copy_text():
    subprocess.run(["powershell", "-command", "Set-Clipboard first"], check=True)


works = murmur.listens(copy_text, lambda: hotkey("C"))


def press(letter):
    if works:
        hotkey(letter)
    else:
        murmur.start({"C": "copy", "V": "paste"}[letter])


def explorer(folder, name):
    path = os.path.join(folder, name) if name else folder
    subprocess.run(f'explorer /select,"{path}"' if name else f'explorer "{path}"', check=False)
    time.sleep(5)
    title = ctypes.create_unicode_buffer(200)
    user.GetWindowTextW(user.GetForegroundWindow(), title, 200)
    common.say(f"in front: {title.value!r}")

    def end():
        keys(ALT, 0x73)
        time.sleep(1)
    return end


field = common.Field(common.chrome())
common.text_and_files(murmur, field, lambda: press("C"), lambda: press("V"), explorer)

murmur.run("clip", "copy", "for the terminal")
out = os.path.join(WORK, "typed")
program = f"open(r'{out}', 'w').write(input())"
console = subprocess.Popen(["conhost.exe", "python", "-c", program],
                           creationflags=subprocess.CREATE_NEW_CONSOLE)
time.sleep(4)
press("V")
time.sleep(4)
keys(RETURN)
time.sleep(2)
got = open(out, encoding="utf-8").read() if os.path.exists(out) else None
check("a text arrives in a console", got == "for the terminal", repr(got))
console.kill()
murmur.log()
common.finish()
