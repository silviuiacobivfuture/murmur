"""What file managers do on sway when keys are pressed by hand. Prints only."""

import base64
import os
import subprocess
import time

from common import WORK, say, start


def shot(what, env):
    done = subprocess.run(["grim", "-s", "0.5", "-"], env=env,
                          capture_output=True)
    say(f"grim: {done.stderr!r}")
    say(f"SHOT {what} {base64.b64encode(done.stdout).decode()}")


def go(env, by_hand):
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
        by_hand("mousemove", "1000", "700", "click", "1")
        time.sleep(0.5)
        by_hand("key", "ctrl+a")
        time.sleep(0.7)
        shot(f"{name}-all", env)
        by_hand("key", "ctrl+c")
        time.sleep(0.7)
        listed = subprocess.run(["wl-paste", "-l"], env=env, capture_output=True, text=True)
        say(f"{name} by hand offers {listed.stdout.split()}")
        subprocess.run(["pkill", "-f", name], check=False)
        process.kill()
        time.sleep(1)
