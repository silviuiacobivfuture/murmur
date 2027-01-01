use super::*;

fn seen(text: &str, language: &str) -> Vec<(String, Ink)> {
    let found = colours_of(text, language).into_iter();
    found.map(|(at, ink)| (text[at].to_owned(), ink)).collect()
}

fn one(text: &str, language: &str, ink: Ink) -> Vec<String> {
    let found = seen(text, language).into_iter();
    found
        .filter(|(_, other)| *other == ink)
        .map(|(text, _)| text)
        .collect()
}

#[test]
fn code_has_notes_texts_numbers_and_words() {
    let code = "fn a<'a>(b: &'a str) { let c = 'x'; \"a\\\"b\" /* ü */ 0xff_u8 1.5e-3 } // end";
    assert_eq!(one(code, "rust", Ink::Word), ["fn", "let"]);
    assert_eq!(one(code, "rust", Ink::Text), ["'x'", "\"a\\\"b\""]);
    assert_eq!(one(code, "rust", Ink::Note), ["/* ü */", "// end"]);
    assert_eq!(one(code, "rust", Ink::Number), ["0xff_u8", "1.5e-3"]);
}

#[test]
fn marks_mean_what_they_do_in_their_language() {
    assert_eq!(one("echo ${#a} a#b # note", "shell", Ink::Note), ["# note"]);
    assert_eq!(
        one("'''a\nb''' 'c'", "python", Ink::Text),
        ["'''a\nb'''", "'c'"]
    );
    assert_eq!(
        one("SELECT a -- b\n/* c", "sql", Ink::Note),
        ["-- b", "/* c"]
    );
    assert_eq!(one("Select", "sql", Ink::Word), ["Select"]);
    assert_eq!(
        one("--[[a\n]] b --c", "lua", Ink::Note),
        ["--[[a\n]]", "--c"]
    );
    assert_eq!(one("a=1 ;b\n ;c", "ini", Ink::Note), [" ;c"]);
    assert_eq!(one("remove\nREM a", "batch", Ink::Note), ["REM a"]);
    assert_eq!(one("{\"a\": true}", "json", Ink::Word), ["true"]);
    assert_eq!(one("+a\n-b\n@@ c", "diff", Ink::Added), ["+a"]);
    let html = "<!-- a --><b c=\"d\">1 < 2</b>";
    assert_eq!(one(html, "html", Ink::Word), ["<b", "</b"]);
    assert_eq!(one(html, "html", Ink::Text), ["\"d\""]);
}

#[test]
fn broken_code_is_read_to_its_end() {
    for text in [
        "\"a\\", "'", "'\\", "`a\\ü", "/*", "0", "é'é", "<a", "<", "</", "\"ü\\ü", "--[[",
    ] {
        for language in [
            "rust",
            "javascript",
            "python",
            "lua",
            "html",
            "go",
            "sql",
            "batch",
        ] {
            for (at, _) in colours_of(text, language) {
                assert!(text.get(at).is_some(), "{text:?} in {language}");
            }
        }
    }
}
