use std::io::{Cursor, Write};

use zip::{ZipWriter, write::SimpleFileOptions};

use super::*;
use crate::{
    child::look,
    limits::{MAX_COLUMNS, MAX_DEPTH, MAX_ROWS},
    samples::*,
};

fn seen(name: &str, bytes: &[u8]) -> Result<View, ViewError> {
    look(name, &mut Cursor::new(bytes))
}

fn zipped(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in parts {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn size_of(picture: &[u8]) -> (u32, u32) {
    let reader = png::Decoder::new(Cursor::new(picture)).read_info().unwrap();
    (reader.info().width, reader.info().height)
}

#[test]
fn the_first_bytes_say_more_than_the_name() {
    let mut mp4 = b"\0\0\0\x20ftypisom".to_vec();
    for (name, head, expected) in [
        ("a.txt", &b"\x89PNG\r\n\x1a\n...."[..], Kind::Picture),
        ("a.png", b"#!/bin/sh\necho", Kind::Text),
        ("a.jpg", b"\n%PDF-1.4", Kind::Pdf),
        ("a.docx", b"PK\x03\x04", Kind::Office),
        ("a.zip", b"PK\x03\x04", Kind::Other),
        ("a.md", b"# Hi", Kind::Markdown),
        ("A.CSV", b"a,b", Kind::Table),
        ("a.rs", b"fn main() {}", Kind::Code("rust")),
        ("Dockerfile", b"FROM x", Kind::Code("shell")),
        ("a.svg", b"<svg onload='x'/>", Kind::Code("xml")),
        ("a.rs", b"\x7fELF\x02\x01\x01\0\0", Kind::Other),
        ("empty", b"", Kind::Text),
        ("a.webp", b"RIFF\0\0\0\0WEBP", Kind::Picture),
        ("a.wav", b"RIFF\0\0\0\0WAVE", Kind::Sound),
        ("a.mp4", &mp4, Kind::Video),
        ("a", b"RIFF", Kind::Text),
        ("a.md", b"ID3 is a tag", Kind::Markdown),
    ] {
        assert_eq!(kind(name, head), expected, "{name}");
    }
    mp4[8..12].copy_from_slice(b"heic");
    assert_eq!(kind("a.heic", &mp4), Kind::Other);
}

#[test]
fn a_text_is_exact_only_if_writing_it_gives_the_same_file() {
    let text = |bytes: &[u8]| {
        let view = seen("a.log", bytes).unwrap();
        let Content::Text { text } = view.content else {
            panic!("{view:?}")
        };
        (text, view.cut, view.exact)
    };
    assert_eq!(text("é\r\n".as_bytes()), ("é\r\n".into(), false, true));
    assert_eq!(text(b"\xef\xbb\xbfa"), ("a".into(), false, false));
    assert_eq!(text(b"\xff\xfea\0\xe9\0"), ("aé".into(), false, false));
    assert_eq!(text(b"caf\xe9"), ("café".into(), false, false));
    // The limit goes through the middle of a sign.
    let (long, cut, exact) = text(format!("a{}", "é".repeat(MAX_TEXT)).as_bytes());
    assert!(cut && !exact && long.len() == MAX_TEXT - 1 && long.ends_with('é'));
    assert!(!text("a".repeat(MAX_TEXT).as_bytes()).1);
}

fn rows(name: &str, text: &str) -> (char, Vec<Vec<String>>, bool, bool) {
    let view = seen(name, text.as_bytes()).unwrap();
    let Content::Table { separator, rows } = view.content else {
        panic!("{view:?}")
    };
    (separator, rows, view.cut, view.exact)
}

#[test]
fn tables_are_read_however_odd_they_are() {
    for (text, separator, expected, exact) in [
        (
            "a,b\n1,2\n",
            ',',
            vec![vec!["a", "b"], vec!["1", "2"]],
            true,
        ),
        (
            "a;b,c;d\r\n;;",
            ';',
            vec![vec!["a", "b,c", "d"], vec!["", "", ""]],
            true,
        ),
        (
            "\"x,\"\"y\"\"\nz\",2",
            ',',
            vec![vec!["x,\"y\"\nz", "2"]],
            true,
        ),
        ("a\tb", '\t', vec![vec!["a", "b"]], true),
        ("a\n\nb", ',', vec![vec!["a"], vec![""], vec!["b"]], true),
        ("a,\"\"", ',', vec![vec!["a", ""]], true),
        // Quotes in the middle, after the end, and without an end.
        ("5\" pipe,1", ',', vec![vec!["5\" pipe", "1"]], true),
        ("\"a\"b,1", ',', vec![vec!["ab", "1"]], false),
        ("\"a,1\n2", ',', vec![vec!["a,1\n2"]], false),
        ("", ',', vec![], true),
        ("a\rb", ',', vec![vec!["a\rb"]], true),
    ] {
        let (found, rows, cut, is_exact) = rows("t.csv", text);
        assert_eq!(
            (found, &rows),
            (
                separator,
                &expected
                    .iter()
                    .map(|row| { row.iter().map(|cell| (*cell).to_owned()).collect() })
                    .collect()
            ),
            "{text:?}"
        );
        assert_eq!((cut, is_exact), (false, exact), "{text:?}");
        // What is written is read as the same table.
        let again = self::rows("t.csv", &write_table(separator, &rows)).1;
        assert_eq!(again, rows, "{text:?}");
    }
    assert_eq!(rows("t.tsv", "a,b\tc").0, '\t');
}

#[test]
fn large_tables_are_cut() {
    let (_, all, cut, exact) = rows("t.csv", &"a\n".repeat(MAX_ROWS));
    assert!(all.len() == MAX_ROWS && !cut && exact);
    let (_, all, cut, exact) = rows("t.csv", &"a\n".repeat(MAX_ROWS + 1));
    assert!(all.len() == MAX_ROWS && cut && !exact);
    let (_, all, cut, exact) = rows("t.csv", &",".repeat(MAX_COLUMNS));
    assert!(all[0].len() == MAX_COLUMNS && cut && !exact);
}

#[test]
fn a_page_is_drawn_as_wide_as_wanted() {
    let file = pdf(3, 200.0, 100.0);
    let view = seen("a.pdf", &file).unwrap();
    let pages = vec![[200.0, 100.0]; 3];
    assert_eq!(view.content, Content::Pdf { pages });
    let picture = pdf::page(file.clone(), 3, 400).unwrap();
    assert_eq!(size_of(&picture), (400, 200));
    let mut reader = png::Decoder::new(Cursor::new(&picture))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    let pixel = |x: usize, y: usize| &pixels[(y * 400 + x) * 3..][..3];
    assert_eq!(pixel(10, 10), [255, 0, 0]);
    assert_eq!(pixel(390, 190), [255, 255, 255]);
    // The words use a font that is not in the file.
    let words = (120..200).any(|x| (60..110).any(|y| pixel(x, y)[0] < 100));
    assert!(words);
    for none in [0, 4, usize::MAX] {
        assert_eq!(pdf::page(file.clone(), none, 400), Err(ViewError::NoPage));
    }
}

#[test]
fn a_huge_or_odd_page_stays_within_the_limits() {
    for (width, height) in [
        (14_400.0, 14_400.0),
        (1e9, 1e9),
        (1.0, 1e6),
        (1e6, 1.0),
        (0.001, 0.001),
        (f32::MAX, 3.0),
    ] {
        let (x, y) = pdf::scale((width, height), u32::MAX).unwrap();
        let (x, y) = (
            f64::from(x) * f64::from(width),
            f64::from(y) * f64::from(height),
        );
        assert!(
            x >= 1.0 && y >= 1.0 && x < 65_535.0 && y < 65_535.0,
            "{x} {y}"
        );
        assert!(x * y <= 40_100_000.0, "{x} {y}");
    }
    for bad in [
        (f32::NAN, 1.0),
        (1.0, f32::INFINITY),
        (0.0, 1.0),
        (-1.0, 1.0),
    ] {
        assert_eq!(pdf::scale(bad, 100), None);
    }
    let long = pdf::page(pdf(1, 10.0, 100_000.0), 1, 4096).unwrap();
    assert!(size_of(&long).1 <= 65_000);
}

#[test]
fn cut_and_broken_pdfs_never_panic() {
    let file = pdf(2, 200.0, 100.0);
    for length in (5..file.len()).step_by(37) {
        let _ = seen("a.pdf", &file[..length]);
        let _ = pdf::page(file[..length].to_vec(), 1, 50);
    }
    for at in (9..file.len()).step_by(23) {
        let mut file = file.clone();
        file[at] ^= 0x15;
        let _ = pdf::page(file, 1, 50);
    }
    assert_eq!(
        seen("a.pdf", b"%PDF-1.7 nothing"),
        Err(ViewError::Unreadable)
    );
}

#[test]
fn documents_give_their_text() {
    let word = zipped(&[(
        "word/document.xml",
        b"<w:document xmlns:w='x'><w:body><w:p><w:r><w:t>Fish &amp; chips &#233;</w:t>\
          <w:tab/><w:t>2</w:t></w:r></w:p>\n<w:p><w:t>&own;end</w:t></w:p></w:body></w:document>",
    )]);
    let slide = |text: &str| format!("<a><p><t>{text}</t></p></a>").into_bytes();
    let (second, tenth) = (slide("two"), slide("ten"));
    let slides = zipped(&[
        ("ppt/presentation.xml", b"<a/>"),
        ("ppt/slides/slide10.xml", &tenth),
        ("ppt/slides/slide2.xml", &second),
    ]);
    let excel = zipped(&[
        ("xl/workbook.xml", b"<a/>"),
        (
            "xl/sharedStrings.xml",
            b"<sst><si><t>Name</t></si><si><r><t>To</t></r><r><t>tal</t></r></si></sst>",
        ),
        (
            "xl/worksheets/sheet1.xml",
            b"<s><row><c r='A1' t='s'><v>0</v></c><c r='D1' t='s'><v>1</v></c></row>\
              <row><c r='B2'><v>7.5</v></c><c r='C2' t='s'><v>99</v></c></row></s>",
        ),
    ]);
    let open = zipped(&[
        (
            "mimetype",
            b"application/vnd.oasis.opendocument.spreadsheet",
        ),
        (
            "content.xml",
            b"<o:a xmlns:o='x'><o:table-row><o:table-cell><o:p>a</o:p></o:table-cell>\
              <o:table-cell><o:p>b</o:p></o:table-cell></o:table-row><o:h>End</o:h></o:a>",
        ),
    ]);
    for (name, file, format, text) in [
        ("a.docx", word, "docx", "Fish & chips é\t2\nend\n"),
        ("a.pptx", slides, "pptx", "Slide 1\ntwo\n\nSlide 2\nten\n"),
        ("a.xlsx", excel, "xlsx", "Sheet 1\nName\t\t\tTotal\n\t7.5\n"),
        ("a.ods", open, "ods", "a\tb\nEnd\n"),
    ] {
        let view = seen(name, &file).unwrap();
        let (format, text) = (format.into(), text.into());
        assert_eq!(view.content, Content::Office { format, text }, "{name}");
        assert!(!view.cut && !view.exact);
    }
}

#[test]
fn documents_that_grow_or_are_broken_are_refused() {
    let nothing = vec![b' '; 51 * 1024 * 1024];
    let bomb = zipped(&[("word/document.xml", &nothing)]);
    assert!(bomb.len() < 200_000);
    assert_eq!(seen("a.docx", &bomb), Err(ViewError::TooLarge));
    // Many parts that are small enough, each on its own.
    let part = &nothing[..20 * 1024 * 1024];
    let many = zipped(&[
        ("ppt/presentation.xml", b"<a/>"),
        ("ppt/slides/slide1.xml", part),
        ("ppt/slides/slide2.xml", part),
        ("ppt/slides/slide3.xml", part),
    ]);
    assert_eq!(seen("a.pptx", &many), Err(ViewError::TooLarge));

    let deep = "<a>".repeat(MAX_DEPTH + 1);
    let deep = zipped(&[("word/document.xml", deep.as_bytes())]);
    assert_eq!(seen("a.docx", &deep), Err(ViewError::Unreadable));
    let long = format!("<p><t>{}</t></p>", "x".repeat(MAX_TEXT + 9));
    let long = seen("a.docx", &zipped(&[("word/document.xml", long.as_bytes())])).unwrap();
    assert!(long.cut);
    assert!(matches!(long.content, Content::Office { text, .. } if text.len() == MAX_TEXT));
    let other = zipped(&[("something.txt", b"x")]);
    for bad in [&other[..], b"PK\x03\x04", &other[..20]] {
        assert_eq!(seen("a.docx", bad), Err(ViewError::Unreadable));
    }
}

#[test]
fn a_file_that_is_too_large_is_not_opened() {
    let mut file = b"%PDF-1.7\n".to_vec();
    file.resize(MAX_FILE as usize + 1, b' ');
    assert_eq!(seen("a.pdf", &file), Err(ViewError::TooLarge));
    // The start of a long text is enough.
    file[0] = b'x';
    assert!(seen("a.txt", &file).unwrap().cut);
}

#[test]
fn a_view_goes_through_json_unchanged() {
    let view = seen("a;b.csv", b"a;b").unwrap();
    let json = serde_json::to_string(&view).unwrap();
    assert_eq!(
        json,
        r#"{"name":"a;b.csv","size":0,"cut":false,"exact":true,"kind":"table","separator":";","rows":[["a","b"]]}"#
    );
    assert_eq!(serde_json::from_str::<View>(&json).unwrap(), view);
}
