//! Somebody who types at a real terminal.

/// Runs its last arguments on a terminal of their own. The first one says what
/// to press when a question is there: `question=keys`, one per line. A question
/// is complete when the line about its keys is. Python is there on every system
/// that is tested.
pub const TYPIST: &str = r#"
import fcntl, os, pty, re, select, signal, struct, sys, termios, time
answers = [line.split("=", 1) for line in sys.argv[1].splitlines()]
names = {"<up>": "\x1b[A", "<down>": "\x1b[B", "<enter>": "\r", "<esc>": "\x1b", "<ctrl-c>": "\x03", "<ctrl-u>": "\x15"}
pid, terminal = pty.fork()
if pid == 0:
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 100, 0, 0))
    os.execvp(sys.argv[2], sys.argv[2:])
seen, rest, end, late = b"", b"", time.time() + 60, False
while time.time() < end:
    if not select.select([terminal], [], [], 1)[0]:
        continue
    try:
        data = os.read(terminal, 4096)
    except OSError:
        break
    if not data:
        break
    seen, rest = seen + data, rest + data
    question = re.escape(answers[0][0].encode()) + rb".*(Esc stops|q leaves|Esc goes back)" if answers else None
    if question and re.search(question, rest, re.S):
        rest = b""
        for key in re.findall("<.*?>|[^<]+", answers.pop(0)[1]):
            os.write(terminal, names.get(key, key).encode())
            time.sleep(0.05)
else:
    late = True
    os.kill(pid, signal.SIGKILL)
sys.stdout.write(seen.decode("utf-8", "replace"))
sys.stdout.flush()
if answers:
    sys.exit("never asked: %s" % answers)
if late:
    sys.exit("it still ran after a minute, maybe with a question that has no answer here")
sys.exit(os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))
"#;
