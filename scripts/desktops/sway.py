"""sway on a screen that nobody sees: one press copies and one press pastes on Wayland too.
It runs in a window of Xvfb, which gives it a keyboard and a mouse as a person has."""

import glob
import json
import os
import subprocess
import time

import common
import look
from common import TEXT, WORK, check, start, until

runtime = os.path.join(WORK, "run")
os.makedirs(runtime, mode=0o700)
os.environ.update(XDG_RUNTIME_DIR=runtime, XDG_SESSION_TYPE="wayland",
                  XDG_CURRENT_DESKTOP="sway", GDK_BACKEND="wayland")
for name in ["DISPLAY", "WAYLAND_DISPLAY"]:
    os.environ.pop(name, None)
config = os.path.join(WORK, "sway.conf")
with open(config, "w", encoding="utf-8") as file:
    file.write("xwayland disable\noutput X11-1 mode --custom 1400x900\n"
               "focus_on_window_activation focus\n")
outside = dict(os.environ, DISPLAY=":79")
start(["Xvfb", ":79", "-screen", "0", "1400x900x24", "-nolisten", "tcp", "-noreset"],
      stderr=subprocess.DEVNULL)
until("Xvfb", lambda: os.path.exists("/tmp/.X11-unix/X79"))
start(["sway", "--config", config], env=dict(outside, WLR_BACKENDS="x11", WLR_RENDERER="pixman"))
socket = until("sway", lambda: glob.glob(runtime + "/sway-ipc.*.sock"))[0]
shown = until("the display", lambda: [name for name in glob.glob(runtime + "/wayland-*")
                                      if not name.endswith(".lock")])[0]
os.environ.update(SWAYSOCK=socket, WAYLAND_DISPLAY=os.path.basename(shown))
murmur = common.Murmur()
start([common.PROGRAM, "desktop"], env=murmur.env)
time.sleep(2)


def sway(*words):
    done = subprocess.run(["swaymsg", *words], env=murmur.env, capture_output=True, text=True)
    return done.stdout


# sway starts programs with its own surroundings, so the command gets those of murmur.
for key, act in [("c", "copy"), ("v", "paste")]:
    script = os.path.join(WORK, act)
    with open(script, "w", encoding="utf-8") as file:
        file.write("#!/usr/bin/python3\nimport os\n"
                   f"os.execve({common.PROGRAM!r}, ['murmur', {act!r}, '--notify'], "
                   f"{murmur.env!r})\n")
    os.chmod(script, 0o755)
    sway("bindsym", f"Ctrl+Alt+Mod4+{key}", "exec", script)


def by_hand(*words):
    subprocess.run(["xdotool", *words], env=outside, check=True)


def hotkey(key):
    """Held for a moment, as a person does."""
    held = ["ctrl", "alt", "super", key]
    by_hand("keydown", "--delay", "20", *held)
    time.sleep(0.3)
    by_hand("keyup", "--delay", "20", *reversed(held))


def in_front():
    nodes = [json.loads(sway("-t", "get_tree") or "{}")]
    while nodes:
        node = nodes.pop()
        if node.get("focused") and node.get("pid"):
            return node["id"], node.get("app_id")
        nodes += node.get("nodes", []) + node.get("floating_nodes", [])
    return None


def opened(command):
    before = in_front()
    process = start(command, env=murmur.env, stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL)
    until(f"a window of {command[0]}", lambda: in_front() not in (None, before), 40)
    time.sleep(1.5)
    common.say(f"in front: {in_front()}")
    return process


def mark():
    by_hand("key", "ctrl+a")
    time.sleep(0.5)


def files(folder, name):
    process = opened(["dbus-run-session", "thunar", folder])
    # Its list has the focus only after a click.
    by_hand("mousemove", "1000", "700", "click", "1")
    time.sleep(0.5)
    if name:
        mark()

    def end():
        if name and "1 file" not in murmur.clips():
            by_hand("key", "ctrl+c")
            time.sleep(1)
            said = murmur.run("copy")
            common.say(f"Ctrl+C by hand there gives: {said.stdout + said.stderr}")
        subprocess.run(["pkill", "-f", "thunar"], check=False)
        common.close(process)
    return end


allowed = murmur.run("hotkeys").stdout
check("murmur may press keys on sway", "does not let" not in allowed, allowed)
by_hand("mousemove", "700", "450")
look.go(murmur.env, by_hand)
field = common.Field(common.chrome())
common.text_and_files(murmur, field, lambda: hotkey("c"), lambda: hotkey("v"), files, mark,
                      common.Board(["wl-copy", "their own ž"], ["wl-paste"], murmur.env))
murmur.run("clip", "copy", stdin=TEXT.encode())
out = os.path.join(WORK, "foot")
terminal = opened(["foot", "sh", "-c", f"cat > {out}"])
hotkey("v")
time.sleep(2)
by_hand("key", "Return", "ctrl+d")
time.sleep(1)
got = open(out, encoding="utf-8").read().strip() if os.path.exists(out) else None
check("the text arrives in a terminal", got == TEXT, repr(got))
common.close(terminal)
murmur.log()
common.finish()
