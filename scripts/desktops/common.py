"""What the tests on real desktops share: a murmur of their own, a page in a real browser
that says what arrives in it, and a log of what murmur did. Only for computers in CI."""

import http.server
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unicodedata

if not os.environ.get("CI"):
    sys.exit("this presses keys and replaces the clipboard, so it runs only in CI")

WINDOWS, MAC = os.name == "nt", sys.platform == "darwin"
EXE = ".exe" if WINDOWS else ""
PROGRAM = os.path.abspath(os.environ.get("MURMUR", f"target/debug/murmur{EXE}"))
WORK = tempfile.mkdtemp(prefix="murmur-desktop-")
PASSWORD = b"correct horse battery\n"
TEXT = "žluťoučký kůň 🐎\nsecond line\n  third, with \"quotes\""
NAME = "a plan ž.txt"
LINE = "a line with ž and 🐎"
results = []


def say(words):
    print(words, flush=True)


def check(what, passed, detail=""):
    results.append((what, bool(passed)))
    say(f"{'ok    ' if passed else 'FAILED'} {what} {detail}")


def until(what, done, patience=30):
    end = time.time() + patience
    while time.time() < end:
        found = done()
        if found:
            return found
        time.sleep(0.1)
    say(f"never happened: {what}")
    return None


def finish():
    for stopped in running:
        stopped.kill()
    bad = [what for what, passed in results if not passed]
    say(f"{len(results) - len(bad)} of {len(results)} work" + "".join(f"\n- {b}" for b in bad))
    sys.exit(1 if bad or not results else 0)


running = []


def start(command, **options):
    process = subprocess.Popen(command, **options)
    running.append(process)
    return process


ALONE = {"desk": "127.0.0.1"}


def stand_in(machine, machines):
    """A `tailscale` that says it is connected, and where the other machines are."""
    bin_folder = os.path.join(WORK, "bin-" + machine)
    os.makedirs(bin_folder)
    nodes = {name: {"HostName": name, "OS": "linux", "UserID": 1, "Online": True,
                    "TailscaleIPs": [address]} for name, address in machines.items()}
    status = {"BackendState": "Running", "Self": nodes.pop(machine), "Peer": nodes}
    source = os.path.join(bin_folder, "tailscale.rs")
    with open(source, "w", encoding="utf-8") as file:
        file.write("fn main() { println!(\"{}\", r#\"" + json.dumps(status) + "\"#) }")
    subprocess.run(["rustc", "-o", os.path.join(bin_folder, "tailscale" + EXE), source],
                   check=True)
    return bin_folder


class Murmur:
    def __init__(self, machine="desk", machines=ALONE, setup="--create home", more=None):
        home = os.path.join(WORK, "home" if machine == "desk" else machine)
        os.makedirs(home)
        self.env = dict(os.environ, **(more or {}))
        self.env["PATH"] = stand_in(machine, machines) + os.pathsep + self.env["PATH"]
        self.env["MURMUR_SILENT"] = "1"
        if os.name != "nt" and sys.platform != "darwin":
            # Without a language, xterm drops a part of each letter such as "ž".
            self.env.setdefault("LANG", "C.UTF-8")
        if WINDOWS:
            self.env["LOCALAPPDATA"] = os.path.join(home, "data")
        else:
            # Short, since a socket may not have a long path.
            self.env["MURMUR_SOCKET"] = os.path.join(tempfile.mkdtemp(dir="/tmp"), "s")
            self.env["XDG_DATA_HOME"] = os.path.join(home, "data")
            if not MAC:
                self.env["HOME"] = home
                # Else i3 and murmur look there, and not in this home.
                self.env.pop("XDG_CONFIG_HOME", None)
        self.start_daemon()
        until("the daemon", lambda: self.run("status").returncode != 3)
        setup = f"setup {setup} --machine {machine} --password-stdin --no-autostart --no-pin --yes"
        made = self.run(*setup.split(), stdin=PASSWORD)
        say(made.stdout + made.stderr)

    def start_daemon(self):
        start([PROGRAM, "daemon", "--port", "47913"], env=self.env)

    def command(self, *words):
        """How to start a program on this machine."""
        return list(words)

    def run(self, *arguments, stdin=b"", **options):
        done = subprocess.run(self.command(PROGRAM, *arguments), input=stdin,
                              capture_output=True, env=self.env, **options)
        done.stdout = done.stdout.decode("utf-8", "replace")
        done.stderr = done.stderr.decode("utf-8", "replace")
        return done

    def keys(self):
        """Waits for the keys as on every desktop that does not do it itself."""
        start([PROGRAM, "desktop"], env=self.env)
        time.sleep(2)
        said = self.run("hotkeys", "install")
        say(said.stdout + said.stderr)

    def clips(self):
        return self.run("clip", "list").stdout

    def log(self):
        said = self.run("logs", "--password-stdin", stdin=PASSWORD)
        lines = [line for line in (said.stdout + said.stderr).splitlines()]
        say("what murmur did:\n" + "\n".join(lines[-60:]))

    def listens(self, copy_text, press):
        """Whether the hotkey starts murmur here. If not, its command is started instead, so
        that the rest is tested all the same."""
        copy_text()
        works = self.new_clip(press)
        check("the hotkey starts murmur", works)
        return works

    def start(self, act):
        done = self.run(act, "--notify")
        say(f"murmur {act}: {(done.stdout + done.stderr).strip()}")

    def new_clip(self, press):
        """Presses the keys for copy, and waits for what they share."""
        before = self.clips()
        press()
        return until("a new clip", lambda: self.clips() != before, 15)


PAGE = """<!doctype html><meta charset=utf-8><title>murmur-field</title>
<body style="margin:0"><textarea id=t style="width:100%;height:90vh" autofocus></textarea>
<script>
const t = document.getElementById('t'), which = location.pathname;
const say = (kind, what) => fetch('/say' + which, {method: 'POST', body: JSON.stringify({kind, what})});
if (which === '/source') { t.value = SOURCE; }
t.oninput = () => say('typed', t.value);
t.onpaste = e => say('pasted', {types: [...e.clipboardData.types],
  files: [...e.clipboardData.files].map(f => [f.name, f.size, f.type])});
const ready = () => { t.focus(); if (which === '/source') t.select();
  if (document.hasFocus()) { say('ready', true); clearInterval(timer); } };
const timer = setInterval(ready, 200);
</script>"""


INPUT = PAGE.replace("<textarea id=t", "<input id=t").replace("></textarea>", ">") \
    .replace("=== '/source'", "=== '/source-input'").replace("SOURCE;", "LINE;")

RICH = """<!doctype html><meta charset=utf-8><title>murmur-rich</title>
<body style="margin:0"><div id=t contenteditable=plaintext-only style="width:100%;height:90vh"></div>
<script>
// As the input of a chat does: files become attachments, and a text goes where the cursor is.
const t = document.getElementById('t'), got = [];
const say = (kind, what) => fetch('/say' + location.pathname, {method: 'POST', body: JSON.stringify({kind, what})});
t.onpaste = async e => {
  const data = e.clipboardData, files = [...data.files], text = data.getData('text/plain');
  const one = {types: [...data.types], text, files: []};
  got.push(one);
  if (files.length) e.preventDefault();
  for (const file of files) one.files.push([file.name, file.type, file.size < 1000 ? await file.text() : '']);
  setTimeout(() => say('rich', {pastes: got, field: t.innerText}), 50);
};
const timer = setInterval(() => { t.focus();
  if (document.hasFocus()) { say('ready', true); clearInterval(timer); } }, 200);
</script>"""


class Field:
    """A page in a browser. What arrives in it is in `said`."""

    def __init__(self, browser):
        self.said, field = {}, self
        # Brings the page to the front, where the system does not do that.
        self.front = lambda: None

        class Answers(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                page = {"/rich": RICH, "/input": INPUT, "/source-input": INPUT}.get(self.path, PAGE)
                page = page.replace("SOURCE", json.dumps(TEXT)).replace("LINE", json.dumps(LINE))
                body = page.encode()
                self.send_response(200)
                self.send_header("content-type", "text/html; charset=utf-8")
                self.end_headers()
                self.wfile.write(body)

            def do_POST(self):
                length = int(self.headers["content-length"])
                told = json.loads(self.rfile.read(length))
                field.said[(self.path[5:], told["kind"])] = told["what"]
                self.send_response(204)
                self.end_headers()

            def log_message(self, *_):
                pass

        self.browser = browser
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Answers)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def open(self, page):
        """Opens a page with the focus in its field. Returns what ends it."""
        self.said = {}
        url = f"http://127.0.0.1:{self.server.server_port}/{page}"
        profile = tempfile.mkdtemp(prefix="browser-", dir=WORK)
        if "firefox" in os.path.basename(self.browser).lower():
            command = [self.browser, "--no-remote", "--profile", profile, "--new-window", url]
        else:
            command = [self.browser, "--no-first-run", "--no-default-browser-check",
                       "--disable-search-engine-choice-screen", "--password-store=basic",
                       "--use-mock-keychain", f"--user-data-dir={profile}", f"--app={url}"]
            if not (WINDOWS or MAC):
                shown = "wayland" if os.environ.get("WAYLAND_DISPLAY") else "x11"
                command += ["--no-sandbox", f"--ozone-platform={shown}"]
        process = start(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        def is_ready():
            if not self.get(page, "ready"):
                self.front()
                time.sleep(0.5)
            return self.get(page, "ready")
        until("the page has the focus", is_ready, 60)
        time.sleep(0.5)
        return process

    def get(self, page, kind):
        return self.said.get((page, kind))


def chrome():
    places = [shutil.which("google-chrome"),
              "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
              r"C:\Program Files\Google\Chrome\Application\chrome.exe"]
    return next(place for place in places if place and os.path.exists(place))


def close(process):
    process.kill()
    process.wait()
    time.sleep(1)


class Board:
    """What a person copied before. `put` and `get` are commands of the system."""

    def __init__(self, put, get, env=None):
        self.put, self.get, self.env, self.before = put, get, env, None

    def now(self):
        asked = subprocess.run(self.get, env=self.env, capture_output=True, timeout=30)
        return asked.stdout.strip()

    def fill(self):
        subprocess.run(self.put, env=self.env, check=True, stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL, timeout=30)
        time.sleep(1)
        self.before = self.now()

    def is_same(self, what):
        until("the same clipboard", lambda: self.now() == self.before, 8)
        now = self.now()
        check(f"{what}: the clipboard is as before", self.before and now == self.before,
              f"{self.before!r} {now!r}")


def text_and_files(murmur, field, copy, paste, folder_window, mark=lambda: None, board=None):
    """The same on each system: a marked text goes into a field of a browser, a marked file
    goes into a field and into another folder. Nobody presses anything but murmur's keys."""
    source = field.open("source")
    # On Linux, a page that marks its own text does not count as a person who does.
    mark()
    time.sleep(0.5)
    check("a marked text is shared", murmur.new_clip(copy), murmur.clips()[-200:])
    close(source)
    target = field.open("target")
    if board:
        board.fill()
    paste()
    until("the text", lambda: field.get("target", "typed"), 15)
    got = field.get("target", "typed")
    check("the text arrives in the field", got == TEXT, repr(got))
    if board:
        board.is_same("a text was pasted")
    close(target)

    here, there = os.path.join(WORK, "here"), os.path.join(WORK, "there")
    os.makedirs(here)
    os.makedirs(there)
    with open(os.path.join(here, NAME), "w", encoding="utf-8") as file:
        file.write("the plan")
    opened = folder_window(here, NAME)
    check("a marked file is shared", murmur.new_clip(copy), murmur.clips()[-200:])
    opened()
    opened = folder_window(there, None)
    if board:
        board.fill()
    paste()
    copied = os.path.join(there, NAME)
    until("the file", lambda: os.path.exists(copied), 15)
    check("the file arrives in the folder", os.path.exists(copied), str(os.listdir(there)))
    if board:
        board.is_same("a file was pasted")
    opened()
    target = field.open("target")
    paste()
    until("the files", lambda: field.get("target", "pasted"), 15)
    got = field.get("target", "pasted") or {}
    # macOS gives "ž" as two characters, also for a file that was copied by hand.
    names = [unicodedata.normalize("NFC", file[0]) for file in got.get("files", [])]
    typed = field.get("target", "typed")
    check("the file arrives in the browser, and nothing else", names == [NAME] and not typed,
          f"{got} typed {typed!r}")
    close(target)
