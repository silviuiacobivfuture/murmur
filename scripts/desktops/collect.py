"""Several texts and files with one paste: two texts and two files are added one by one with
the key that adds, and one press of the key for paste gives all of them. The field is like the
input of a chat: it has a paste handler that takes files."""

import os
import shutil
import subprocess
import time

import common
from common import WORK, check, say, until

TEXTS = ["first ž text", "second text\n  with two lines"]
FILES = {"plan ž.txt": "the plan", "notes.md": "the notes"}
PICTURE = bytes.fromhex(
    "89504e470d0a1a0a0000000d4948445200000001000000010806000000"
    "1f15c4890000000d49444154789c6360f8cfc0f01f0005050102"
    "a0c25f5b0000000049454e44ae426082")


def offer(kind, data):
    """As if a program had copied it. Its key is pressed next."""
    subprocess.run(["xclip", "-selection", "clipboard", "-i", "-t", kind], input=data, check=True)
    time.sleep(0.3)


def uris(names):
    folder = os.path.join(WORK, "collected")
    return "".join(f"file://{folder}/{name}\r\n" for name in names).replace(" ", "%20").encode()


def add(murmur, press, kind, data, expected):
    offer(kind, data)
    press("ctrl+alt+super+equal")
    # The newest one is below the head of the table.
    newest = lambda: "".join(murmur.clips().splitlines()[1:2])
    until(expected, lambda: expected in newest(), 15)
    check(f"the key that adds: {expected}", expected in newest(), newest())
    time.sleep(0.5)


def paste(field, press, count):
    process = field.open("rich")
    press("ctrl+alt+super+v")
    until(f"{count} pastes", lambda: len((field.get("rich", "rich") or {}).get("pastes", [])) >= count, 12)
    time.sleep(1)
    got = field.get("rich", "rich") or {"pastes": [], "field": ""}
    common.close(process)
    return got


def files_of(*pastes):
    return [(name, text) for one in pastes for name, _, text in one["files"]]


def go(murmur, press, in_terminal):
    folder = os.path.join(WORK, "collected")
    os.makedirs(folder)
    for name, text in FILES.items():
        with open(os.path.join(folder, name), "w", encoding="utf-8") as file:
            file.write(text)
    browsers = [name for name in ["google-chrome", "firefox"] if shutil.which(name)]
    fields = {name: common.Field(shutil.which(name)) for name in browsers}
    names = list(FILES)

    say("\nOne file alone")
    offer("text/uri-list", uris(names[:1]))
    murmur.new_clip(lambda: press("ctrl+alt+super+c"))
    for name, field in fields.items():
        got = paste(field, press, 1)
        arrived = files_of(*got["pastes"])
        check(f"{name}: one file arrives as the file", arrived == [(names[0], "the plan")], str(got))

    say("\nTwo texts and two files")
    offer("UTF8_STRING", TEXTS[0].encode())
    murmur.new_clip(lambda: press("ctrl+alt+super+c"))
    add(murmur, press, "text/uri-list", uris(names[:1]), "1 text and 1 file")
    add(murmur, press, "UTF8_STRING", TEXTS[1].encode(), "2 texts and 1 file")
    add(murmur, press, "text/uri-list", uris(names[1:]), "2 texts and 2 files")
    joined = "\n\n".join(TEXTS)
    for name, field in fields.items():
        got = paste(field, press, 3 if name == "firefox" else 2)
        pastes = got["pastes"]
        check(f"{name}: the texts arrive first, with an empty line between",
              pastes and pastes[0]["text"] == joined and not pastes[0]["files"], str(got))
        check(f"{name}: then the files arrive as files",
              files_of(*pastes[1:]) == list(FILES.items()), str(got))
        # Firefox keeps several spaces in that way.
        written = got["field"].replace("\xa0", " ").strip()
        check(f"{name}: the field has the texts once", written == joined, repr(written))
    check("a terminal gets only the texts", in_terminal() == joined, "")

    say("\nTwo files alone")
    offer("text/uri-list", uris(names))
    murmur.new_clip(lambda: press("ctrl+alt+super+c"))
    for name, field in fields.items():
        got = paste(field, press, 2 if name == "firefox" else 1)
        check(f"{name}: both files arrive", files_of(*got["pastes"]) == list(FILES.items()), str(got))
    add(murmur, press, "UTF8_STRING", TEXTS[0].encode(), "1 text and 2 files")

    say("\nWithout one press, both kinds are offered together")
    murmur.run("config", "set", "paste-at-cursor", "off")
    for name, field in fields.items():
        process = field.open("rich")
        press("ctrl+alt+super+v")
        time.sleep(3)
        press("ctrl+v")
        time.sleep(2)
        say(f"{name}: ctrl+v gives {field.get('rich', 'rich')}")
        common.close(process)
    murmur.run("config", "set", "paste-at-cursor", "on")

    say("\nWhat the field makes of each kind alone")
    for kind, data in [("text/uri-list", uris(names)), ("image/png", PICTURE),
                       ("UTF8_STRING", TEXTS[1].encode())]:
        for name, field in fields.items():
            process = field.open("rich")
            offer(kind, data)
            press("ctrl+v")
            time.sleep(2)
            say(f"{name}: {kind} gives {field.get('rich', 'rich')}")
            common.close(process)

    add(murmur, press, "UTF8_STRING", TEXTS[1].encode(), "2 texts and 2 files")
    murmur.run("clip", "remove", "1")
    check("one part is removed", "2 texts and 1 file" in murmur.clips(), murmur.clips()[-300:])
    murmur.run("clip", "clear")
    check("all is cleared", "empty" in murmur.run("clip", "show").stdout)
