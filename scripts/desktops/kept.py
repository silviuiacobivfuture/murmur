"""The clipboard of the person is the same before and after each key of murmur, in all of its
formats and bytes. In real programs, and with CopyQ, which keeps a list of what was copied."""

import os
import shutil
import subprocess
import tempfile
import time

import common
from common import WORK, check, say, start, until

# Qt offers several formats at once, as most programs do, and stays as a program does.
OWNER = """
import sys
from PyQt5.QtCore import QMimeData, QUrl
from PyQt5.QtGui import QImage, QGuiApplication
app = QGuiApplication(['owner'])
data, kind = QMimeData(), sys.argv[1]
if kind == 'text':
    data.setText('their own \\u017e'); data.setHtml('<b>their own</b>')
    data.setData('chromium/x-web-custom-data', bytes(range(256)))
if kind == 'picture':
    picture = QImage(300, 200, QImage.Format_RGB32)
    picture.fill(0x336699); data.setImageData(picture)
if kind == 'file':
    data.setUrls([QUrl.fromLocalFile('/etc/hostname')])
    data.setData('x-special/gnome-copied-files', b'cut\\nfile:///etc/hostname')
app.clipboard().setMimeData(data); app.exec()"""
KINDS = ["text", "picture", "file"]
# Only murmur adds these, and only CopyQ reads them.
ADDED = {"application/x-copyq-owner", "application/x-copyq-hidden"}


def given(target):
    asked = subprocess.run(["xclip", "-selection", "clipboard", "-o", "-t", target],
                           capture_output=True, timeout=20)
    return asked.stdout


def all_of_it():
    names = [name for name in given("TARGETS").decode().split()
             if "/" in name or name in ("UTF8_STRING", "STRING")]
    return {name: given(name) for name in names}


def primary():
    """For the log: what is marked now, and when that and the copy were made."""
    def ask(selection, target):
        asked = subprocess.run(["xclip", "-selection", selection, "-o", "-t", target],
                               capture_output=True, timeout=20)
        return asked.stdout.decode(errors="replace").strip()
    say(f"marked: {ask('primary', 'UTF8_STRING')!r} at {ask('primary', 'TIMESTAMP')}, "
        f"copied at {ask('clipboard', 'TIMESTAMP')}")


def own(kind):
    """Another program has this on the clipboard now."""
    before = all_of_it()
    process = start(["/usr/bin/python3", "-c", OWNER, kind], stderr=subprocess.DEVNULL)
    until("the owner", lambda: all_of_it() not in ({}, before), 15)
    return process, all_of_it()


def is_same(what, before):
    def now():
        return {name: data for name, data in all_of_it().items() if name not in ADDED}
    until("the same clipboard", lambda: now() == before, 8)
    after = now()
    sizes = {name: (len(before.get(name, b"")), len(after.get(name, b"")))
             for name in before | after if before.get(name) != after.get(name)}
    check(f"{what}: the clipboard is as before", after == before, f"{len(before)} formats {sizes}")


def go(murmur, press, window, files_in):
    here, there = os.path.join(WORK, "here"), os.path.join(WORK, "kept")
    os.makedirs(there)
    fields = {name: common.Field(shutil.which(name)) for name in ["google-chrome", "firefox"]}
    copy, paste = lambda: press("ctrl+alt+super+c"), lambda: press("ctrl+alt+super+v")

    say("\nThe clipboard is as before: copy")
    for name, field in fields.items():
        # A field with many lines first, to see if the browser marks in both kinds.
        page = field.open("source")
        owner, _ = own("text")
        press("End")
        press("ctrl+a")
        time.sleep(0.5)
        primary()
        common.close(owner)
        common.close(page)
        page = field.open("source-input")
        press("ctrl+a")
        time.sleep(0.5)
        primary()
        for kind in KINDS:
            owner, before = own(kind)
            # Marked again after it, since the newest counts.
            press("End")
            press("ctrl+a")
            time.sleep(0.5)
            primary()
            if kind == "picture":
                # As with the mouse, which marks a whole line with three clicks.
                subprocess.run(["xdotool", "mousemove", "60", "300", "click", "--repeat", "3",
                                "--delay", "60", "1"], check=True)
                time.sleep(0.5)
                primary()
            murmur.new_clip(copy)
            shown = murmur.run("clip", "show").stdout.strip()
            check(f"{name}, a text marked in an input field", shown == common.LINE, repr(shown))
            is_same(f"{name}, copy beside a {kind}", before)
            common.close(owner)
        common.close(page)
    for kind in KINDS:
        owner, before = own(kind)
        end = files_in("thunar")(here, True)
        murmur.new_clip(copy)
        newest = "".join(murmur.clips().splitlines()[1:2])
        check(f"thunar, a file beside a {kind}", "1 file" in newest, newest)
        is_same(f"thunar, copy beside a {kind}", before)
        end()
        common.close(owner)

    say("\nThe clipboard is as before: paste")
    murmur.run("clip", "copy", common.LINE)
    for name, field in fields.items():
        for place in ["input", "target", "rich"]:
            for kind in KINDS:
                owner, before = own(kind)
                page = field.open(place)
                paste()
                said = "rich" if place == "rich" else "typed"
                until("the text", lambda: field.get(place, said), 15)
                got = field.get(place, said)
                got = got["field"] if got and place == "rich" else got
                check(f"{name}, {place}: the text arrives", (got or "").strip() == common.LINE, repr(got))
                is_same(f"{name}, paste in {place} beside a {kind}", before)
                common.close(page)
                common.close(owner)
    for name, command in [("xterm", ["xterm", "-e", "sh", "-c", f"cat > '{there}/out'"]),
                          ("mousepad", ["dbus-run-session", "mousepad"])]:
        for kind in KINDS:
            owner, before = own(kind)
            # Mousepad would ask about the texts of the last time, in a window without a field.
            fresh = tempfile.mkdtemp(dir=WORK)
            env = dict(murmur.env, XDG_DATA_HOME=fresh, XDG_CONFIG_HOME=fresh, XDG_STATE_HOME=fresh)
            process = window(name)(start(command, env=env, stderr=subprocess.DEVNULL))
            paste()
            time.sleep(1)
            is_same(f"{name}, paste beside a {kind}", before)
            if name == "xterm":
                press("Return")
                time.sleep(0.5)
                with open(os.path.join(there, "out"), encoding="utf-8") as file:
                    got = file.read()
            else:
                subprocess.run(["xclip", "-selection", "clipboard", "-i"], input=b"x", check=True)
                press("ctrl+a")
                press("ctrl+c")
                time.sleep(0.5)
                got = given("UTF8_STRING").decode()
                subprocess.run(["pkill", "mousepad"], check=False)
            check(f"{name}: the text arrives", got.strip() == common.LINE, repr(got))
            common.close(process)
            common.close(owner)
    murmur.run("clip", "copy", "--file", os.path.join(here, common.NAME))
    for kind in KINDS:
        owner, before = own(kind)
        end = files_in("thunar")(there, None)
        paste()
        copied = os.path.join(there, common.NAME)
        until("the file", lambda: os.path.exists(copied), 15)
        check(f"thunar: the file arrives beside a {kind}", os.path.exists(copied))
        is_same(f"thunar, paste beside a {kind}", before)
        os.path.exists(copied) and os.remove(copied)
        end()
        common.close(owner)
    with_copyq(murmur, copy, paste, files_in, fields["google-chrome"])
    beside_moonlight(murmur, press, paste, window)
    murmur.log()


def beside_moonlight(murmur, press, paste, window):
    """With its settings, and a window that has its name."""
    say("\nBeside Moonlight")
    folder = os.path.join(murmur.env["HOME"], ".config", "Moonlight Game Streaming Project")
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, "Moonlight.conf"), "w", encoding="utf-8") as file:
        file.write("[General]\ncapturesyskeys=0\n")
    for turned, hotkeys, doctor in [
            ("on", "work on the computer that you see", "the keys of murmur work in a stream"),
            ("off", "murmur config set stream-keys on", "see `murmur hotkeys`")]:
        murmur.run("config", "set", "stream-keys", turned)
        for command, words in [("hotkeys", hotkeys), ("doctor", doctor)]:
            shown = " ".join(murmur.run(command).stdout.split())
            check(f"{command} tells of Moonlight, stream-keys {turned}", words in shown,
                  shown[-700:])
    murmur.run("config", "set", "stream-keys", "on")
    owner, before = own("text")
    got = os.path.join(WORK, "stream")
    process = window("xterm")(start(["xterm", "-class", "Moonlight", "-name", "moonlight", "-e", "sh", "-c",
                                     f"cat > '{got}'"], env=murmur.env, stderr=subprocess.DEVNULL))
    paste()
    time.sleep(3)
    press("Return")
    time.sleep(1)
    with open(got, encoding="utf-8") as file:
        said = file.read()
    check("no key goes into the stream", said == "\n", repr(said))
    is_same("a paste in the stream", before)
    common.close(process)
    common.close(owner)
    shutil.rmtree(folder)


def with_copyq(murmur, copy, paste, files_in, field):
    say("\nWith CopyQ")
    if not shutil.which("copyq"):
        check("CopyQ is here", False)
        return

    def ask(*words):
        return subprocess.run(["copyq", *words], env=murmur.env, capture_output=True,
                              text=True, timeout=30).stdout.strip()
    start(["copyq"], env=murmur.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    until("CopyQ", lambda: ask("size").isdigit(), 20)
    owner, before = own("text")
    until("its first line", lambda: ask("size") not in ("", "0"), 15)
    time.sleep(1)
    lines = ask("size")
    end = files_in("thunar")(os.path.join(WORK, "here"), True)
    copy()
    time.sleep(3)
    is_same("CopyQ runs, copy in thunar", before)
    say(f"CopyQ has {lines} lines before and {ask('size')} after: {ask('read', '0', '1', '2')!r}")
    end()
    lines = ask("size")
    murmur.run("clip", "copy", common.LINE)
    page = field.open("target")
    paste()
    until("the text", lambda: field.get("target", "typed"), 15)
    time.sleep(3)
    check("CopyQ runs: the text arrives", field.get("target", "typed") == common.LINE)
    is_same("CopyQ runs, paste", before)
    after = ask("size")
    check("CopyQ has no new line after a paste", after == lines,
          f"{lines} {after} {ask('read', '0', '1', '2')!r}")
    common.close(page)
    common.close(owner)
    subprocess.run(["xclip", "-selection", "clipboard", "-i"], input=b"by hand", check=True)
    until("a line of CopyQ", lambda: ask("size") != after, 10)
    check("CopyQ still sees what a person copies", ask("size") != after)
    ask("exit")
