"""Two computers, each with a desktop and a murmur of its own. The one in front of the person
shows the other one in the real Moonlight, which the real Sunshine streams. A file copied on
one goes into the file manager of the other, with one press for each. Linux only, as root can
give a part of this computer a network of its own there."""

import base64
import getpass
import json
import os
import signal
import ssl
import subprocess
import time
import urllib.request

import common
from common import NAME, PROGRAM, TEXT, WORK, check, say, until

MACHINES = {"desk": "100.64.0.1", "laptop": "100.64.0.2"}
NEAR, FAR = ":81", ":82"
COPY, PASTE = "ctrl+alt+super+c", "ctrl+alt+super+v"
TOOLS = os.environ["STREAM_TOOLS"]
ADMIN = "someone:something"
os.environ.pop("WAYLAND_DISPLAY", None)


def root(*words, **options):
    return subprocess.run(["sudo", *words], check=True, **options)


def network():
    inside = ["ip", "netns", "exec", "far"]
    root("ip", "netns", "add", "far")
    root("ip", "link", "add", "near0", "type", "veth", "peer", "name", "far0", "netns", "far")
    root("ip", "addr", "add", MACHINES["desk"] + "/30", "dev", "near0")
    root("ip", "link", "set", "near0", "up")
    root(*inside, "ip", "addr", "add", MACHINES["laptop"] + "/30", "dev", "far0")
    root(*inside, "ip", "link", "set", "far0", "up")
    root(*inside, "ip", "link", "set", "lo", "up")
    root("ping", "-c", "1", "-W", "5", MACHINES["laptop"], stdout=subprocess.DEVNULL)


class Far(common.Murmur):
    """In the other network. A program there gets its surroundings in its command, since sudo
    keeps none of them."""

    def command(self, *words):
        given = [f"{name}={value}" for name, value in self.env.items()]
        return ["sudo", "ip", "netns", "exec", "far", "sudo", "-u", getpass.getuser(), "env", "-i",
                *given, *words]

    def begin(self, *words, log=subprocess.DEVNULL):
        # This computer is thrown away afterwards, and only root could end them.
        return subprocess.Popen(self.command(*words), stdin=subprocess.DEVNULL, stdout=log,
                                stderr=log, start_new_session=True)

    def start_daemon(self):
        self.begin(PROGRAM, "daemon", "--port", "47913")


def begin(machine, *words):
    """Starts a program of the person on this machine."""
    if isinstance(machine, Far):
        return machine.begin(*words)
    return common.start(list(words), env=machine.env, stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL)


def tool(machine, *words):
    return subprocess.run(machine.command(*words), env=machine.env, capture_output=True,
                          text=True)


def screen(display):
    common.start(["Xvfb", display, "-screen", "0", "1280x800x24", "-nolisten", "tcp", "-noreset"],
                 stderr=subprocess.DEVNULL)
    until("Xvfb", lambda: os.path.exists(f"/tmp/.X11-unix/X{display[1:]}"))


def desktop(machine):
    config = os.path.join(machine.env["HOME"], ".config/i3")
    os.makedirs(config)
    with open(os.path.join(config, "config"), "w", encoding="utf-8") as file:
        file.write("font pango:monospace 8\nfocus_on_window_activation focus\n")
    begin(machine, "i3")
    until("i3", lambda: tool(machine, "i3-msg", "-t", "get_version").returncode == 0)
    begin(machine, PROGRAM, "desktop")
    time.sleep(2)
    said = machine.run("hotkeys", "install")
    say(said.stdout + said.stderr)
    tool(machine, "i3-msg", "reload")


def press(machine, keys):
    tool(machine, "xdotool", "key", keys)


def active(machine):
    found = tool(machine, "xdotool", "getactivewindow")
    return found.stdout.strip() if found.returncode == 0 else None


def opened(machine, *words, patience=40):
    before = active(machine)
    process = begin(machine, *words)
    is_open = until(f"a window of {words[0]}", lambda: active(machine) not in (None, before), patience)
    time.sleep(3)
    say(f"in front: {tool(machine, 'xdotool', 'getactivewindow', 'getwindowname').stdout.strip()!r}")
    return process if is_open else None


def files(machine, folder, is_marked):
    opened(machine, "dbus-run-session", "thunar", folder)
    if is_marked:
        press(machine, "ctrl+a")
        time.sleep(0.5)


def end(machine, name):
    tool(machine, "xdotool", "getactivewindow", "windowkill")
    time.sleep(2)
    say(f"ended {name}")


def board(machine, *words, given=None):
    return subprocess.run(machine.command("xclip", "-selection", "clipboard", *words),
                          env=machine.env, input=given, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL, timeout=20).stdout


def own(machine):
    """What the person has on the clipboard, which murmur gives back."""
    words = b"their own"
    subprocess.run(machine.command("xclip", "-selection", "clipboard", "-i"), env=machine.env,
                   input=words, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    time.sleep(0.5)


def is_own(machine, what):
    until("the same clipboard", lambda: board(machine, "-o") == b"their own", 10)
    now = board(machine, "-o")
    check(f"{what}: the clipboard is as before", now == b"their own", repr(now))


def sunshine(far):
    """The real one. Its own page takes the PIN of Moonlight."""
    config = os.path.join(far.env["HOME"], "sunshine.conf")
    with open(config, "w", encoding="utf-8") as file:
        file.write("capture = x11\nencoder = software\nsunshine_name = laptop\n")
    user, password = ADMIN.split(":")
    subprocess.run(far.command("sunshine", config, "--creds", user, password), capture_output=True)
    with open(os.path.join(WORK, "sunshine.log"), "wb") as log:
        far.begin("sunshine", config, log=log)

    def api(body=None):
        request = urllib.request.Request(f"https://{MACHINES['laptop']}:47990/api/pin", data=body)
        request.add_header("Authorization", "Basic " + base64.b64encode(ADMIN.encode()).decode())
        request.add_header("Content-Type", "application/json")
        trust = ssl._create_unverified_context()
        try:
            with urllib.request.urlopen(request, context=trust, timeout=20) as answer:
                return json.load(answer)
        except (OSError, ValueError):
            return None
    return api if until("Sunshine", lambda: api() is not None, 40) else None


def moonlight(near, far):
    """Opens the stream. Returns whether it is the real one."""
    api = sunshine(far)
    near.env.update(QT_QUICK_BACKEND="software", SDL_AUDIODRIVER="dummy", LIBGL_ALWAYS_SOFTWARE="1")
    program = os.path.join(TOOLS, "squashfs-root/AppRun")
    host = MACHINES["laptop"]
    log = open(os.path.join(WORK, "moonlight.log"), "wb")
    if api:
        pair = common.start([program, "pair", host, "--pin", "1234"], env=near.env, stdout=log,
                            stderr=log)
        asked = until("the request to pair", lambda: (api() or {}).get("pairings"), 40)
        if asked:
            body = {"pairing_id": asked[0]["id"], "pin": "1234", "name": "desk"}
            say(f"paired: {api(json.dumps(body).encode())}")
            time.sleep(3)
        pair.send_signal(signal.SIGTERM)
        time.sleep(2)
        common.start([program, "stream", host, "Desktop", "--display-mode", "windowed",
                      "--resolution", "1024x600", "--fps", "30", "--video-decoder", "software",
                      "--video-codec", "H.264"], env=near.env, stdout=log, stderr=log)

    def title():
        return tool(near, "xdotool", "getactivewindow", "getwindowname").stdout.strip()
    is_real = bool(api and until("the stream", lambda: title() == "laptop - Moonlight", 60))
    time.sleep(5)
    sockets = subprocess.run(["sudo", "ip", "netns", "exec", "far", "cat", "/proc/net/udp",
                              "/proc/net/udp6"], capture_output=True, text=True).stdout
    shown = tool(near, "xprop", "-id", active(near) or "0", "WM_CLASS", "_NET_WM_PID").stdout
    check("the real Moonlight shows the other computer", is_real and ":BB7E" in sockets,
          f"{title()!r} {shown!r} port {':BB7E' in sockets}")
    if not is_real or ":BB7E" not in sockets:
        for name in ["sunshine.log", "moonlight.log"]:
            with open(os.path.join(WORK, name), encoding="utf-8", errors="replace") as file:
                say(f"{name}:\n" + "".join(file.readlines()[-60:]))
        tool(near, "pkill", "-f", "squashfs-root")
        time.sleep(2)
        # So that the rest is tested all the same.
        far.begin("python3", "-c", "import socket, time; s = socket.socket(2, 2); "
                  "s.bind(('0.0.0.0', 47998)); time.sleep(7200)")
        opened(near, "xterm", "-name", "moonlight", "-class", "Moonlight", "-T", "laptop - Moonlight",
               "-e", "sh", "-c", f"cat > {WORK}/stream", "stream", host, "Desktop")
    return is_real


def folder(name):
    path = os.path.join(WORK, name)
    os.makedirs(path)
    return path


def arrives(where, what):
    until("the file", lambda: os.listdir(where), 20)
    # A second paste would bring a second file, or a question.
    time.sleep(3)
    got = {name: open(os.path.join(where, name), encoding="utf-8").read()
           for name in os.listdir(where)}
    check(what, got == {NAME: "the plan"}, str(got))


def main():
    network()
    for display in [NEAR, FAR]:
        screen(display)
    near = common.Murmur("desk", MACHINES, more={"DISPLAY": NEAR})
    far = Far("laptop", MACHINES, "--join home --through desk", {"DISPLAY": FAR})
    desktop(near)
    desktop(far)
    say(near.run("machines").stdout)
    here, there, back = folder("here"), folder("there"), folder("back")
    with open(os.path.join(here, NAME), "w", encoding="utf-8") as file:
        file.write("the plan")

    say("\nA file is copied on the near computer")
    own(near)
    files(near, here, True)
    check("a marked file is shared", near.new_clip(lambda: press(near, COPY)), near.clips()[-300:])
    is_own(near, "copy here")
    end(near, "Thunar here")
    until("the file on the other machine", lambda: "1 file" in far.clips(), 20)

    say("\nIt is pasted in the file manager that Moonlight shows")
    files(far, there, False)
    own(far)
    moonlight(near, far)
    press(near, PASTE)
    arrives(there, "one press pastes the file in the computer in the stream")
    is_own(near, "paste in the stream, near")
    is_own(far, "paste in the stream, far")
    end(far, "Thunar there")

    say("\nAnd the other way: copied in the stream, and pasted here")
    opened(far, "xterm", "-e", "sh", "-c", f"cat > {WORK}/typed")
    near.run("clip", "copy", stdin=TEXT.encode())
    time.sleep(3)
    press(near, PASTE)
    time.sleep(4)
    press(far, "Return")
    time.sleep(1)
    with open(os.path.join(WORK, "typed"), encoding="utf-8") as file:
        got = file.read().rstrip("\n")
    check("one press pastes a text in a terminal in the stream", got == TEXT, repr(got))
    end(far, "xterm there")
    files(far, there, True)
    check("one press copies the file in the computer in the stream",
          near.new_clip(lambda: press(near, COPY)) and "1 file" in near.clips().splitlines()[1],
          near.clips()[-300:])
    is_own(far, "copy in the stream, far")
    # The stream stays open behind it.
    files(near, back, False)
    press(near, PASTE)
    arrives(back, "one press pastes that file here")
    is_own(near, "paste here")
    for machine in [near, far]:
        machine.log()


try:
    main()
finally:
    common.finish()
