"""sway on a screen that nobody sees: one press copies and one press pastes on Wayland too.
The keys come from wtype, which holds them as a person does."""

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
os.environ.update(XDG_RUNTIME_DIR=runtime, WLR_BACKENDS="headless", WLR_RENDERER="pixman",
                  WLR_LIBINPUT_NO_DEVICES="1", XDG_SESSION_TYPE="wayland",
                  XDG_CURRENT_DESKTOP="sway", GDK_BACKEND="wayland")
for name in ["DISPLAY", "WAYLAND_DISPLAY"]:
    os.environ.pop(name, None)
config = os.path.join(WORK, "sway.conf")
with open(config, "w", encoding="utf-8") as file:
    file.write("xwayland disable\noutput HEADLESS-1 resolution 1400x900\n"
               "focus_on_window_activation focus\n")
start(["sway", "--config", config])
socket = until("sway", lambda: glob.glob(runtime + "/sway-ipc.*.sock"))[0]
shown = until("the display", lambda: [name for name in glob.glob(runtime + "/wayland-*")
                                      if not name.endswith(".lock")])[0]
os.environ.update(SWAYSOCK=socket, WAYLAND_DISPLAY=os.path.basename(shown))
murmur = common.Murmur()
# Without a keyboard, no window gets the focus. wtype takes its own away when it ends.
start(["wtype", "-s", "7200000"], env=murmur.env)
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


def hotkey(key):
    subprocess.run(["wtype", "-M", "ctrl", "-M", "alt", "-M", "logo", key, "-s", "300",
                    "-m", "logo", "-m", "alt", "-m", "ctrl"], env=murmur.env, check=True)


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
    subprocess.run(["wtype", "-M", "ctrl", "a", "-m", "ctrl"], env=murmur.env, check=True)
    time.sleep(0.5)


def files(folder, name):
    process = opened(["dbus-run-session", "thunar", folder])
    # Its list has the focus only after a click.
    for act in [("set", "1000", "700"), ("press", "button1"), ("release", "button1")]:
        common.say(sway("seat", "-", "cursor", *act).strip())
    if name:
        mark()

    def end():
        if name and "1 file" not in murmur.clips():
            subprocess.run(["wtype", "-M", "ctrl", "c", "-m", "ctrl"], env=murmur.env, check=True)
            time.sleep(1)
            said = murmur.run("copy")
            common.say(f"Ctrl+C by hand there gives: {said.stdout + said.stderr}")
        subprocess.run(["pkill", "-f", "thunar"], check=False)
        common.close(process)
    return end


allowed = murmur.run("hotkeys").stdout
check("murmur may press keys on sway", "does not let" not in allowed, allowed)
look.go(murmur.env)
field = common.Field(common.chrome())
common.text_and_files(murmur, field, lambda: hotkey("c"), lambda: hotkey("v"), files, mark,
                      common.Board(["wl-copy", "their own ž"], ["wl-paste"], murmur.env))
murmur.run("clip", "copy", stdin=TEXT.encode())
out = os.path.join(WORK, "foot")
terminal = opened(["foot", "sh", "-c", f"cat > {out}"])
hotkey("v")
time.sleep(2)
subprocess.run(["wtype", "-k", "Return", "-M", "ctrl", "d", "-m", "ctrl"], env=murmur.env,
               check=True)
time.sleep(1)
got = open(out, encoding="utf-8").read().strip() if os.path.exists(out) else None
check("the text arrives in a terminal", got == TEXT, repr(got))
common.close(terminal)
murmur.log()
common.finish()
