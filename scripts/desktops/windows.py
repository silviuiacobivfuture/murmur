"""Windows: one press copies, one press pastes, with the Explorer, a browser and a console."""

import ctypes
import ctypes.wintypes
import os
import subprocess
import time

import common
from common import WORK, check

murmur = common.Murmur()
murmur.keys()
user = ctypes.windll.user32
CONTROL, ALT, SUPER, RETURN, UP = 0x11, 0x12, 0x5B, 0x0D, 2


def keys(*codes):
    for code in codes:
        user.keybd_event(code, 0, 0, 0)
        time.sleep(0.02)
    for code in reversed(codes):
        user.keybd_event(code, 0, UP, 0)
        time.sleep(0.02)


def hotkey(letter):
    keys(CONTROL, ALT, SUPER, ord(letter))


def copy_text():
    subprocess.run(["powershell", "-command", "Set-Clipboard first"], check=True)


def control():
    """Whether a hotkey of a program without murmur works on this computer at all."""
    registered = user.RegisterHotKey(None, 1, 0x4007, ord("K"))
    hotkey("K")
    message, came = ctypes.wintypes.MSG(), False
    end = time.time() + 3
    while time.time() < end and not came:
        came = bool(user.PeekMessageW(ctypes.byref(message), None, 0x0312, 0x0312, 1))
        time.sleep(0.05)
    user.UnregisterHotKey(None, 1)
    common.say(f"a hotkey of Python: registered {bool(registered)}, came {came}")


control()
common.say(murmur.run("hotkeys").stdout)


def processes():
    running = subprocess.run(["powershell", "-command", "Get-CimInstance Win32_Process -Filter "
                              "\"name like 'murmur%'\" | Select-Object -Expand CommandLine"],
                             capture_output=True, text=True)
    common.say("murmur runs as:\n" + running.stdout)


works = murmur.listens(copy_text, lambda: hotkey("C"))
processes()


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
    if name:
        # Into the list, and then all that is in it.
        keys(CONTROL, ord("A"))
        time.sleep(0.5)
        keys(CONTROL, ord("C"))
        time.sleep(1)
        offered = subprocess.run(["powershell", "-command",
                                  "(Get-Clipboard -Format FileDropList).FullName"],
                                 capture_output=True, text=True)
        common.say(f"Ctrl+C by hand there copies {offered.stdout.strip()!r}")
        subprocess.run(["powershell", "-command", "Set-Clipboard other"], check=True)

    def end():
        keys(ALT, 0x73)
        time.sleep(1)
    return end


def page_to_front():
    found = user.FindWindowExW(None, None, "Chrome_WidgetWin_1", None)
    title = ctypes.create_unicode_buffer(200)
    while found:
        user.GetWindowTextW(found, title, 200)
        if title.value.startswith("murmur-") and found != user.GetForegroundWindow():
            # Windows lets only the program with the last key do this.
            keys(ALT)
            user.SetForegroundWindow(found)
        found = user.FindWindowExW(None, found, "Chrome_WidgetWin_1", None)


field = common.Field(common.chrome())
field.front = page_to_front
common.text_and_files(murmur, field, lambda: press("C"), lambda: press("V"), explorer,
                      board=common.Board(["powershell", "-command", "Set-Clipboard 'their own'"],
                                         ["powershell", "-command", "Get-Clipboard -Raw"]))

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
