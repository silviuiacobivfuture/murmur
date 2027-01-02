"""i3 on a screen that nobody sees: one press copies, one press pastes. Then it shows what
each kind of program makes of copied files, since some of them paste only a name."""

import os
import shutil
import subprocess
import time

import collect
import common
import kept
from common import WORK, check, say, start, until

display = ":77"
os.environ["DISPLAY"] = display
os.environ.pop("WAYLAND_DISPLAY", None)
start(["Xvfb", display, "-screen", "0", "1400x900x24", "-nolisten", "tcp", "-noreset"],
      stderr=subprocess.DEVNULL)
until("Xvfb", lambda: os.path.exists("/tmp/.X11-unix/X77"))
murmur = common.Murmur()
config = os.path.join(murmur.env["HOME"], ".config/i3")
os.makedirs(config)
with open(os.path.join(config, "config"), "w", encoding="utf-8") as file:
    file.write("font pango:monospace 8\nfocus_on_window_activation focus\n")
start(["i3"], env=murmur.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
until("i3", lambda: subprocess.run(["i3-msg", "-t", "get_version"], env=murmur.env,
                                   capture_output=True).returncode == 0)
murmur.keys()
subprocess.run(["i3-msg", "reload"], env=murmur.env, check=True, capture_output=True)


def press(keys):
    subprocess.run(["xdotool", "key", keys], check=True)


def window(*wanted):
    """Waits until the window in front is another one than before."""
    def active():
        found = subprocess.run(["xdotool", "getactivewindow"], capture_output=True, text=True)
        return found.stdout.strip() if found.returncode == 0 else None
    before = active()

    def opened(process):
        until(f"a window of {wanted}", lambda: active() not in (None, before), 40)
        time.sleep(3)
        named = subprocess.run(["xdotool", "getactivewindow", "getwindowname"],
                               capture_output=True, text=True)
        say(f"in front: {named.stdout.strip()!r}")
        return process
    return opened


def files_in(program):
    def show(folder, name):
        opened = window(program)
        process = opened(start(["dbus-run-session", program, folder], env=murmur.env,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
        if name:
            if program == "nautilus":
                # Its list has the focus only after a click.
                subprocess.run(["xdotool", "mousemove", "1000", "700", "click", "1"], check=True)
                time.sleep(0.5)
            press("ctrl+a")
            time.sleep(0.5)

        def end():
            subprocess.run(["pkill", "-f", program], check=False)
            common.close(process)
        return end
    return show


def in_terminal():
    out = os.path.join(WORK, "terminal")
    opened = window("xterm")
    # Without bracketed paste, `cat` gets what was pasted as it is.
    process = opened(start(["xterm", "-e", "sh", "-c", f"cat > '{out}'"], env=murmur.env))
    press("ctrl+alt+shift+v")
    time.sleep(3)
    press("Return")
    time.sleep(1)
    common.close(process)
    with open(out, encoding="utf-8") as file:
        return file.read().rstrip("\n")


collect.go(murmur, press, in_terminal)
murmur.log()
field = common.Field(common.chrome())
common.text_and_files(murmur, field, lambda: press("ctrl+alt+shift+c"),
                      lambda: press("ctrl+alt+shift+v"), files_in("thunar"),
                      lambda: press("ctrl+a"))
murmur.log()

say("\nWhat was marked or copied last, and not what murmur still holds from before")


def newest():
    return "".join(murmur.clips().splitlines()[1:2])


copy = lambda: press("ctrl+alt+shift+c")
for name in ["google-chrome", "firefox"]:
    page = common.Field(shutil.which(name))
    end = files_in("thunar")(os.path.join(WORK, "here"), True)
    murmur.new_clip(copy)
    end()
    # The window of the file is closed, and murmur keeps the file on the clipboard.
    murmur.run("paste")
    again = murmur.run("copy").stdout.strip()
    check("an older copy says so", again.startswith(f"Shared again: {common.NAME}, copied "), again)
    source = page.open("source")
    press("ctrl+a")
    time.sleep(0.5)
    murmur.new_clip(copy)
    check(f"{name}: a text marked after a file is shared", "  text  " in newest(), newest())
    target = page.open("target")
    press("ctrl+alt+shift+v")
    until("the text", lambda: page.get("target", "typed"), 15)
    got = page.get("target", "typed")
    check(f"{name}: and it arrives", got == common.TEXT, repr(got))
    common.close(target)
    # The text stays marked in its window.
    end = files_in("thunar")(os.path.join(WORK, "here"), True)
    murmur.new_clip(copy)
    check(f"{name}: a file copied after a text is shared", "  1 file  " in newest(), newest())
    end()
    target = page.open("target")
    press("ctrl+alt+shift+v")
    until("the file", lambda: page.get("target", "pasted"), 15)
    got = page.get("target", "pasted") or {}
    check(f"{name}: and it arrives", [one[0] for one in got.get("files", [])] == [common.NAME], str(got))
    common.close(target)
    common.close(source)
    subprocess.run(["pkill", "-f", name], check=False)
murmur.log()

kept.go(murmur, press, window, files_in)

say("\nWhat file managers offer, and what murmur makes of it")
source = os.path.join(WORK, "here")
for program in ["pcmanfm", "thunar", "nemo", "caja", "nautilus"]:
    if not shutil.which(program):
        continue
    subprocess.run(["xclip", "-selection", "clipboard", "-i"], input=b"old", check=True)
    shared = None
    end = files_in(program)(source, True)
    press("ctrl+c")
    time.sleep(1)
    offered = subprocess.run(["xclip", "-selection", "clipboard", "-o", "-t", "TARGETS"],
                             capture_output=True, text=True).stdout.split()
    shared = murmur.run("copy").stdout.strip()
    check(f"{program}: a copied file is a file for murmur", common.NAME in shared,
          f"{shared} | {' '.join(offered)}")
    end()

say("\nWhat programs paste, if only files are on the clipboard")
WIDGETS = {
    "gtk3 entry": """
import gi, sys; gi.require_version('Gtk', '3.0'); from gi.repository import Gtk
w = Gtk.Window(); e = Gtk.Entry(); w.add(e); w.show_all(); w.present(); e.grab_focus()
e.connect('changed', lambda *_: open(sys.argv[1], 'w').write(e.get_text())); Gtk.main()""",
    "gtk4 entry": """
import gi, sys; gi.require_version('Gtk', '4.0'); from gi.repository import Gtk
def go(app):
    w = Gtk.ApplicationWindow(application=app); e = Gtk.Entry(); w.set_child(e); w.present()
    e.grab_focus()
    e.connect('changed', lambda *_: open(sys.argv[1], 'w').write(e.get_text()))
a = Gtk.Application(); a.connect('activate', go); a.run([])""",
    "qt entry": """
import sys; from PyQt5.QtWidgets import QApplication, QLineEdit
a = QApplication([]); e = QLineEdit(); e.show(); e.activateWindow(); e.setFocus()
e.textChanged.connect(lambda t: open(sys.argv[1], 'w').write(t)); a.exec()""",
    "qt text": """
import sys; from PyQt5.QtWidgets import QApplication, QTextEdit
a = QApplication([]); e = QTextEdit(); e.show(); e.activateWindow(); e.setFocus()
e.textChanged.connect(lambda: open(sys.argv[1], 'w').write(e.toPlainText())); a.exec()""",
}
TERMINALS = {
    "xterm": (["xterm", "-e"], "shift+Insert"),
    "gnome-terminal": (["dbus-run-session", "gnome-terminal", "--wait", "--"], "ctrl+shift+v"),
    "xfce4-terminal": (["dbus-run-session", "xfce4-terminal", "--disable-server", "-x"],
                       "ctrl+shift+v"),
    "kitty": (["kitty"], "ctrl+shift+v"),
    "alacritty": (["alacritty", "-e"], "ctrl+shift+v"),
    "konsole": (["dbus-run-session", "konsole", "-e"], "ctrl+shift+v"),
}
murmur.run("clip", "copy", "--file", os.path.join(source, common.NAME))


def outcome(name, command, keys, out):
    subprocess.run([common.PROGRAM, "paste"], env=murmur.env, check=True, capture_output=True)
    env = dict(murmur.env, LIBGL_ALWAYS_SOFTWARE="1")
    opened = window(name)
    process = opened(start(command, env=env, stderr=subprocess.DEVNULL))
    press(keys)
    time.sleep(1)
    press("Return")
    time.sleep(1)
    got = open(out, encoding="utf-8").read().strip() if os.path.exists(out) else None
    say(f"{name:16} pastes {got!r}")
    common.close(process)


for name, script in WIDGETS.items():
    out = os.path.join(WORK, name.replace(" ", "-"))
    outcome(name, ["/usr/bin/python3", "-c", script, out], "ctrl+v", out)
for name, (command, keys) in TERMINALS.items():
    if shutil.which(name):
        out = os.path.join(WORK, name)
        outcome(name, [*command, "sh", "-c", f"cat > {out}"], keys, out)
for browser in ["google-chrome", "firefox"]:
    subprocess.run([common.PROGRAM, "paste"], env=murmur.env, check=True, capture_output=True)
    field = common.Field(shutil.which(browser))
    process = field.open("target")
    press("ctrl+v")
    time.sleep(2)
    say(f"{browser:16} pastes {field.get('target', 'typed')!r}, files {field.get('target', 'pasted')}")
    common.close(process)
    subprocess.run(["pkill", "-f", browser], check=False)
common.finish()
