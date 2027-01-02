"""What file managers do on sway when keys are pressed by hand. Prints only."""

import base64
import os
import subprocess
import time

from common import WORK, say, start


def shot(what, env):
    done = subprocess.run(["grim", "-s", "0.5", "-t", "jpeg", "-q", "40", "-"], env=env,
                          capture_output=True)
    say(f"SHOT {what} {base64.b64encode(done.stdout).decode()}")


def keys(env, *words):
    subprocess.run(["wtype", *words], env=env, check=False)
    time.sleep(0.7)


def go(env):
    folder = os.path.join(WORK, "look")
    os.makedirs(folder)
    with open(os.path.join(folder, "one.txt"), "w", encoding="utf-8") as file:
        file.write("x")
    seats = subprocess.run(["swaymsg", "-t", "get_seats"], env=env, capture_output=True, text=True)
    say(seats.stdout)
    for name in ["thunar", "nautilus", "pcmanfm", "nemo"]:
        subprocess.run(["wl-copy", "old"], env=env, check=False, stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL)
        process = start(["dbus-run-session", name, folder], env=env, stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL)
        time.sleep(7)
        shot(f"{name}-open", env)
        keys(env, "-M", "ctrl", "a", "-m", "ctrl")
        shot(f"{name}-all", env)
        keys(env, "-M", "ctrl", "c", "-m", "ctrl")
        listed = subprocess.run(["wl-paste", "-l"], env=env, capture_output=True, text=True)
        say(f"{name} by hand offers {listed.stdout.split()}")
        subprocess.run(["pkill", "-f", name], check=False)
        process.kill()
        time.sleep(1)
