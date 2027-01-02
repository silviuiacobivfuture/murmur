//! One press copies and one press pastes, on a real X server with i3: from the keys to the
//! text where the cursor is.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod apart;
mod sealed;

use std::{
    fs,
    io::Write,
    net::UdpSocket,
    process::{Command, Stdio},
};

use murmur_proto::{KeyAct, LocalAsk};
use sealed::{Home, PROGRAM, Running, wait_for};

const COPY: &str = "ctrl+alt+super+c";
const PASTE: &str = "ctrl+alt+super+v";

/// i3 with murmur's keys, and a daemon with a room. `None` if something is missing here.
fn desk(home: &mut Home, number: u32) -> Option<[Running; 3]> {
    for (tool, argument) in [
        ("xclip", "-version"),
        ("xdotool", "version"),
        ("xterm", "-version"),
    ] {
        let found = Command::new(tool).arg(argument).output();
        if found.is_err() {
            eprintln!("{tool} is missing, so this was not tested");
            return None;
        }
    }
    let screen = home.screen(number)?;
    fs::write(home.path(".config/i3/config"), "font pango:monospace 8\n").unwrap();
    let i3 = home.i3()?;
    let daemon = home.daemon();
    home.ok(&["hotkeys", "install"]);
    assert!(home.i3_msg(&["reload"]).0);
    Some([daemon, i3, screen])
}

fn press(home: &Home, keys: &str) {
    let pressed = home.seal("xdotool", &["key", keys]).status().unwrap();
    assert!(pressed.success(), "{keys}");
}

/// Marks or copies a text in another program. It ends when something else is marked.
fn take(home: &Home, selection: &str, text: &str) {
    let mut xclip = home.seal("xclip", &["-selection", selection, "-i"]);
    let xclip = xclip.stdin(Stdio::piped()).stdout(Stdio::null());
    let mut xclip = xclip.stderr(Stdio::null()).spawn().unwrap();
    let mut input = xclip.stdin.take().unwrap();
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    assert!(xclip.wait().unwrap().success());
}

fn copied(home: &Home, format: &str, bytes: &[u8]) {
    let mut xclip = home.seal("xclip", &["-selection", "clipboard", "-i", "-t", format]);
    let xclip = xclip.stdin(Stdio::piped()).stdout(Stdio::null());
    let mut xclip = xclip.stderr(Stdio::null()).spawn().unwrap();
    xclip.stdin.take().unwrap().write_all(bytes).unwrap();
    assert!(xclip.wait().unwrap().success());
    wait_for("xclip copied nothing", || {
        on_clipboard(home, format) == bytes
    });
}

fn on_clipboard(home: &Home, format: &str) -> Vec<u8> {
    let given = ["-selection", "clipboard", "-o", "-t", format];
    home.seal("xclip", &given).output().unwrap().stdout
}

/// A window that writes what it receives into a file.
fn window(home: &Home, class: &str, file: &str) -> Running {
    let script = format!("cat > {}", home.path(file).display());
    // A window of any other program pastes with Ctrl+V.
    let usual = "*VT100.translations: #override Ctrl <Key>v: insert-selection(CLIPBOARD)";
    let mut xterm = home.seal("xterm", &["-name", class, "-class", class, "-u8"]);
    // Without a language, xterm itself drops a part of each letter such as "č".
    xterm.env("LANG", "C.UTF-8");
    if class != "XTerm" {
        // Its name would say that it is an xterm.
        xterm.args(["-xrm", usual, "-name", &class.to_lowercase()]);
    }
    let xterm = xterm.args(["-e", "sh", "-c", &script]).spawn().unwrap();
    wait_for("no window opened", || {
        let active = home.seal("xdotool", &["getactivewindow"]).output().unwrap();
        active.status.success() && home.path(file).exists()
    });
    Running(xterm)
}

fn notice(home: &Home, wanted: &str) -> String {
    let mut all = String::new();
    let begun = std::time::Instant::now();
    while !all.contains(wanted) {
        let is_late = begun.elapsed() > sealed::PATIENCE;
        assert!(!is_late, "no notice said {wanted:?}, only: {all}");
        std::thread::sleep(std::time::Duration::from_millis(50));
        all += &home.notices();
    }
    all
}

#[test]
fn a_marked_text_arrives_where_the_cursor_is() {
    if !apart::is_outside() {
        return;
    }
    for (class, keys, number) in [("XTerm", "Shift+Insert", 2100), ("Field", "Ctrl+V", 2500)] {
        // Each with a new screen: nothing watches here, and xclip does not say when it took
        // something.
        let mut home = Home::new();
        let Some(_desk) = desk(&mut home, number) else {
            return;
        };
        let text = format!("žluťoučký 🐎 for {class}");
        // What the Human has on the clipboard is there after each key, just as before.
        let (html, old) = ("text/html", b"<b>their own</b>");
        copied(&home, html, old);
        take(&home, "primary", &text);
        press(&home, COPY);
        let shared = format!("Shared: text, {} characters", text.chars().count());
        notice(&home, &shared);
        assert_eq!(on_clipboard(&home, html), old);
        // Something else is marked since, which must not be what arrives.
        take(&home, "primary", "wrong");

        let _window = window(&home, class, class);
        press(&home, PASTE);
        let said = notice(&home, "Pasted: text, ");
        assert!(said.contains("from this machine, just now"), "{said}");
        let pressed = format!("murmur pressed {keys} in {class}.");
        assert!(said.contains(&pressed), "{said}");
        // No key of the hotkey is still pressed, so this is what it looks like.
        press(&home, "x");
        press(&home, "Return");
        // What is no text is shown too, since it says what went wrong.
        let typed = || fs::read(home.path(class)).unwrap();
        wait_for("nothing arrived", || typed().ends_with(b"\n"));
        let all = typed();
        let seen = String::from_utf8_lossy(&all);
        assert_eq!(seen, format!("{text}x\n"), "{all:x?}");
        wait_for("the clipboard is another one", || {
            on_clipboard(&home, html) == old
        });
    }
}

#[test]
fn the_same_copy_again_says_so_and_stays_one_line() {
    if !apart::is_outside() {
        return;
    }
    let mut home = Home::new();
    let Some(_desk) = desk(&mut home, 3300) else {
        return;
    };
    take(&home, "primary", "a plan");
    press(&home, COPY);
    notice(&home, "Shared: text, 6 characters");
    // For a moment, another press counts as the same long one.
    std::thread::sleep(std::time::Duration::from_secs(1));
    press(&home, COPY);
    let said = notice(&home, "Shared again: text, 6 characters, copied just now");
    assert!(said.contains("Nothing new was marked or copied since."));
    let listed = home.seal(sealed::PROGRAM, &["clip"]).output().unwrap();
    let listed = String::from_utf8(listed.stdout).unwrap();
    assert_eq!(listed.matches("a plan").count(), 1, "{listed}");
}

#[test]
fn files_wait_at_a_terminal_and_can_be_saved_there() {
    if !apart::is_outside() {
        return;
    }
    let mut home = Home::new();
    let Some(_desk) = desk(&mut home, 2900) else {
        return;
    };
    let file = home.path("a plan.txt");
    fs::write(&file, "the plan").unwrap();
    home.ok(&["clip", "copy", "--file", file.to_str().unwrap()]);
    let terminal = window(&home, "XTerm", "typed");
    press(&home, PASTE);
    let said = notice(&home, ": 1 file from this machine");
    assert!(said.contains("murmur paste --here"), "{said}");
    press(&home, "Return");
    let typed = || fs::read_to_string(home.path("typed")).unwrap();
    wait_for("the terminal took no key", || typed().ends_with('\n'));
    assert_eq!(typed(), "\n", "a name was pasted as text");
    drop(terminal);

    let folder = home.path("there");
    fs::create_dir(&folder).unwrap();
    for name in ["a plan.txt", "a plan (1).txt"] {
        let mut here = home.seal(sealed::PROGRAM, &["paste", "--here"]);
        let output = here.current_dir(&folder).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let saved = fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(saved, "the plan");
    }
}

#[test]
fn beside_moonlight_the_notice_names_the_keys_once_and_no_key_goes_astray() {
    if !apart::is_outside() {
        return;
    }
    let mut home = Home::new();
    let Some(_desk) = desk(&mut home, 3700) else {
        return;
    };
    let folder = home.path(".config/Moonlight Game Streaming Project");
    fs::create_dir_all(&folder).unwrap();
    let settings = folder.join("Moonlight.conf");
    fs::write(&settings, "[General]\ncapturesyskeys=0\n").unwrap();

    let keys = "In a Moonlight stream, paste with Ctrl+Alt+Super+V.";
    take(&home, "primary", "one");
    press(&home, COPY);
    let said = notice(&home, "Shared: text, 3 characters");
    assert!(said.contains(keys), "{said}");
    // Nothing here can show a notice, so murmur does not count it as seen.
    let seen = home.path("data/murmur/moonlight-told");
    assert!(!seen.exists());
    fs::write(seen, keys).unwrap();
    // For a moment, another press counts as the same long one.
    std::thread::sleep(std::time::Duration::from_secs(1));
    take(&home, "primary", "four");
    press(&home, COPY);
    let said = notice(&home, "Shared: text, 4 characters");
    assert!(!said.contains("Moonlight"), "{said}");
    let shown = home.ok(&["hotkeys"]);
    assert!(
        shown.contains("work on the computer that you see"),
        "{shown}"
    );

    // murmur got the key, so the other computer did not.
    take(&home, "clipboard", "their own");
    let _window = window(&home, "Moonlight", "stream");
    press(&home, PASTE);
    notice(&home, "the key did not reach the computer in the stream");
    assert_eq!(on_clipboard(&home, "UTF8_STRING"), b"their own");
    press(&home, "Return");
    wait_for("the window got nothing", || {
        fs::read(home.path("stream")).unwrap() == b"\n"
    });
    // murmur only read its settings.
    let now = fs::read_to_string(&settings).unwrap();
    assert_eq!(now, "[General]\ncapturesyskeys=0\n");
}

/// What the daemon asks of this machine when the key arrived at the one in front of the Human.
fn asked(home: &Home, act: Option<KeyAct>) -> String {
    let mut program = home.seal(PROGRAM, &["local"]);
    let program = program.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut program = program.spawn().unwrap();
    let ask = serde_json::to_vec(&LocalAsk::InStream { act }).unwrap();
    program.stdin.take().unwrap().write_all(&ask).unwrap();
    String::from_utf8(program.wait_with_output().unwrap().stdout).unwrap()
}

#[test]
fn the_computer_in_the_stream_copies_and_pastes_in_its_own_window() {
    if !apart::is_outside() {
        return;
    }
    let mut home = Home::new();
    let Some(_desk) = desk(&mut home, 4100) else {
        return;
    };
    // The test has no network of its own, so this could be a real stream.
    if home.murmur(&["hotkeys"]).1.contains("is streamed now") {
        eprintln!("somebody streams this computer, so this was not tested");
        return;
    }
    take(&home, "primary", "abc");
    assert!(asked(&home, Some(KeyAct::Copy)).contains("stream.none"));
    // As Sunshine has it during a stream.
    let Ok(_stream) = UdpSocket::bind(("127.0.0.1", 47998)) else {
        return;
    };
    assert!(!asked(&home, None).contains("stream."));
    let copy = asked(&home, Some(KeyAct::Copy));
    assert!(copy.contains("text, 3 characters"), "{copy}");
    assert!(!copy.contains("abc"), "{copy}");
    take(&home, "clipboard", "their own");
    let _window = window(&home, "Field", "field");
    let paste = asked(&home, Some(KeyAct::Paste));
    assert!(paste.contains("text, 3 characters"), "{paste}");
    press(&home, "Return");
    wait_for("the text did not arrive", || {
        fs::read(home.path("field")).unwrap() == b"abc\n"
    });
    assert_eq!(on_clipboard(&home, "UTF8_STRING"), b"their own");
    home.ok(&["config", "set", "stream-keys", "off"]);
    assert!(asked(&home, Some(KeyAct::Paste)).contains("stream.off"));
}
