//! Descriptions and comments: Plane stores them as HTML, and agents read text.

use serde::{Deserialize, Serialize};

use crate::text::{cut, lines};

const HTML: usize = 256 * 1024;
const TEXT: usize = 64 * 1024;

/// A description or a comment in both forms. Whoever wrote it is not trusted: the
/// HTML can contain anything and must never be shown as a page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichText {
    /// As Plane has it, but at most 256 KiB.
    pub html: String,
    /// The same without markup, at most 64 KiB, with one line for each paragraph.
    pub text: String,
    /// Whether one of the two was shortened. Such a text must not be written back,
    /// because the rest would be lost.
    pub is_cut: bool,
}

impl RichText {
    pub(crate) fn new(mut html: String) -> Self {
        let mut text = html_to_text(&html);
        let is_cut = cut(&mut text, TEXT) | cut(&mut html, HTML);
        Self { html, text, is_cut }
    }
}

/// Makes HTML for Plane from plain text: an empty line begins a new paragraph.
pub fn text_to_html(text: &str) -> String {
    let text = lines(text);
    let mut out = String::new();
    for paragraph in text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        let escaped = paragraph
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\n', "<br>");
        out.push_str(&format!("<p>{escaped}</p>"));
    }
    if out.is_empty() {
        out.push_str("<p></p>");
    }
    out
}

struct Tag<'a> {
    name: String,
    attributes: &'a str,
    closes: bool,
}

/// The tag at the start of `rest`, which begins with `<`, and what follows it.
fn tag(rest: &str) -> Option<(Tag<'_>, &str)> {
    let inner = rest.strip_prefix('<')?;
    let (closes, inner) = match inner.strip_prefix('/') {
        Some(inner) => (true, inner),
        None => (false, inner),
    };
    if !inner.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut quote = None;
    let end = inner.find(|c| match quote {
        Some(open) => {
            if c == open {
                quote = None;
            }
            false
        }
        None if c == '"' || c == '\'' => {
            quote = Some(c);
            false
        }
        None => c == '>',
    })?;
    let (all, after) = inner.split_at(end);
    let name_end = all
        .find(|c: char| c.is_whitespace() || c == '/')
        .unwrap_or(all.len());
    let (name, attributes) = all.split_at(name_end);
    let tag = Tag {
        name: name.to_ascii_lowercase(),
        attributes,
        closes,
    };
    Some((tag, after.get(1..).unwrap_or_default()))
}

/// The value of an attribute, with its entities read.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    let mut rest = attributes;
    while let Some(at) = rest.find(name) {
        let (before, found) = rest.split_at(at);
        rest = found.get(name.len()..)?;
        if !before.is_empty() && !before.ends_with(char::is_whitespace) {
            continue;
        }
        let Some(value) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
        let value = match quote {
            Some(quote) => value.get(1..)?.split(quote).next()?,
            None => value.split(char::is_whitespace).next()?,
        };
        return Some(entities(value));
    }
    None
}

fn entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        // The longest one that matters is shorter than this.
        let end = from.bytes().take(12).position(|byte| byte == b';');
        let read = end.and_then(|end| Some((entity(from.get(1..end)?)?, end)));
        let (c, length) = read.map_or(('&', 1), |(c, end)| (c, end + 1));
        out.push(c);
        rest = from.get(length..).unwrap_or_default();
    }
    out + rest
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "hellip" => '…',
        "ndash" => '–',
        "mdash" => '—',
        _ => {
            let number = name.strip_prefix('#')?;
            let number = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(number)?
        }
    })
}

#[derive(Default)]
struct Writer {
    out: String,
    /// The lists around this place, with the number of the next entry if they count.
    lists: Vec<Option<u32>>,
    /// The addresses of the links around this place, and where their text begins.
    links: Vec<(String, usize)>,
    /// How many `<pre>` are open.
    kept: u32,
}

impl Writer {
    fn text(&mut self, raw: &str) {
        let text = entities(raw);
        if self.kept > 0 {
            self.out.push_str(&text);
            return;
        }
        for c in text.chars() {
            if !c.is_whitespace() {
                self.out.push(c);
            } else if !self.out.is_empty() && !self.out.ends_with([' ', '\n']) {
                self.out.push(' ');
            }
        }
    }

    fn new_line(&mut self) {
        self.out.truncate(self.out.trim_end_matches(' ').len());
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    fn entry(&mut self, attributes: &str) {
        self.new_line();
        let depth = self.lists.len().saturating_sub(1).min(8);
        self.out.push_str(&"  ".repeat(depth));
        match self.lists.last_mut() {
            Some(Some(number)) => {
                self.out.push_str(&format!("{number}. "));
                *number = number.saturating_add(1);
            }
            _ => self.out.push_str("- "),
        }
        match attribute(attributes, "data-checked").as_deref() {
            Some("true") => self.out.push_str("[x] "),
            Some(_) => self.out.push_str("[ ] "),
            None => {}
        }
    }

    fn close_link(&mut self) {
        let Some((address, from)) = self.links.pop() else {
            return;
        };
        // An address that differs from its text is what a reader has to see.
        let shown = self.out.get(from..).unwrap_or_default().trim();
        if !address.is_empty() && shown != address {
            self.out.push_str(&format!(" ({address})"));
        }
    }

    fn tag(&mut self, tag: &Tag<'_>) {
        match (tag.name.as_str(), tag.closes) {
            ("br", _) => {
                self.out.truncate(self.out.trim_end_matches(' ').len());
                self.out.push('\n');
            }
            ("ul", false) => self.lists.push(None),
            ("ol", false) => self.lists.push(Some(1)),
            ("ul" | "ol", true) => {
                self.lists.pop();
                self.new_line();
            }
            ("li", false) => self.entry(tag.attributes),
            // An entry begins with its first paragraph on the same line.
            ("p" | "div", false) if self.at_entry() => {}
            ("pre", false) => {
                self.new_line();
                self.kept += 1;
            }
            ("pre", true) => {
                self.kept = self.kept.saturating_sub(1);
                self.new_line();
            }
            ("td" | "th", true) => self.out.push_str(" | "),
            ("a", false) => {
                let address = attribute(tag.attributes, "href").unwrap_or_default();
                self.links.push((address, self.out.len()));
            }
            ("a", true) => self.close_link(),
            ("img" | "image-component", false) => {
                match attribute(tag.attributes, "alt").filter(|alt| !alt.is_empty()) {
                    Some(alt) => self.out.push_str(&format!("[image: {alt}]")),
                    None => self.out.push_str("[image]"),
                }
            }
            ("mention-component", false) => {
                let name = attribute(tag.attributes, "entity_name");
                self.out.push('@');
                self.out.push_str(name.as_deref().unwrap_or("someone"));
            }
            (
                "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "table"
                | "tr" | "hr" | "li" | "section",
                _,
            ) => self.new_line(),
            _ => {}
        }
    }

    fn at_entry(&self) -> bool {
        let last = self.out.rsplit('\n').next().unwrap_or_default().trim();
        !self.lists.is_empty()
            && (matches!(last, "-" | "- [ ]" | "- [x]")
                || last
                    .strip_suffix('.')
                    .is_some_and(|n| n.parse::<u32>().is_ok()))
    }
}

/// The text of a description or comment without its markup.
pub fn html_to_text(html: &str) -> String {
    let mut writer = Writer::default();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let (before, from) = rest.split_at(at);
        writer.text(before);
        if let Some(comment) = from.strip_prefix("<!--") {
            rest = comment.split_once("-->").map_or("", |(_, after)| after);
            continue;
        }
        let Some((tag, after)) = tag(from) else {
            // A lone sign, or an unfinished tag at the end.
            writer.text("<");
            rest = from.get(1..).unwrap_or_default();
            continue;
        };
        rest = after;
        if !tag.closes && matches!(tag.name.as_str(), "script" | "style") {
            rest = skip(rest, &tag.name);
            continue;
        }
        writer.tag(&tag);
    }
    writer.text(rest);
    lines(writer.out.trim())
}

/// What comes after the end of a script, whose text nobody needs to read.
fn skip<'a>(rest: &'a str, name: &str) -> &'a str {
    let mut rest = rest;
    while let Some((_, after)) = rest.split_once("</") {
        if after
            .get(..name.len())
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            return after.split_once('>').map_or("", |(_, after)| after);
        }
        rest = after;
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_become_text() {
        for (html, text) in [
            ("<p></p>", ""),
            (
                "<p>One &amp; two</p><p>Three<br/>four</p>",
                "One & two\nThree\nfour",
            ),
            (
                "<h1>Goal</h1>\n  <p>Do   <b>it</b> now</p>",
                "Goal\nDo it now",
            ),
            (
                "<ul><li><p>a</p></li><li><p>b</p><ol><li><p>c</p></li><li>d</li></ol></li></ul>",
                "- a\n- b\n  1. c\n  2. d",
            ),
            (
                "<ul data-type=\"taskList\"><li data-checked=\"true\"><p>x</p></li><li data-checked='false'><p>y</p></li></ul>",
                "- [x] x\n- [ ] y",
            ),
            (
                "<a href=\"https://evil.example/?a=1&amp;b\">https://good.example</a>",
                "https://good.example (https://evil.example/?a=1&b)",
            ),
            (
                "<a target=_blank href=https://a.example>https://a.example</a>",
                "https://a.example",
            ),
            ("<pre><code>a\n  b &lt; c</code></pre>", "a\n  b < c"),
            ("a<script>alert('<p>')</SCRIPT>b<!-- <b> -->c", "abc"),
            (
                "<mention-component entity_name=\"user\" id=x></mention-component> hi",
                "@user hi",
            ),
            ("<img alt=\"a > b\" src=x>", "[image: a > b]"),
            ("1 < 2 &unknown; &#8364; &#x41;&#0;", "1 < 2 &unknown; € A"),
            ("&#x202e;abc <b unfinished", "abc <b unfinished"),
        ] {
            assert_eq!(html_to_text(html), text, "{html}");
        }
    }

    #[test]
    fn text_survives_the_way_there_and_back() {
        let text = "First <b> & \"x\"\nsecond line\n\nNew paragraph";
        let html = text_to_html(text);
        assert_eq!(
            html,
            "<p>First &lt;b&gt; &amp; &quot;x&quot;<br>second line</p><p>New paragraph</p>"
        );
        assert_eq!(html_to_text(&html), text.replace("\n\n", "\n"));
        assert_eq!(text_to_html(" \n"), "<p></p>");
    }

    #[test]
    fn long_and_strange_texts_do_no_harm() {
        let long = RichText::new(format!("<p>{}</p>", "ș".repeat(200_000)));
        assert!(long.is_cut && long.html.len() <= HTML && long.text.len() <= TEXT);
        for html in [
            "<",
            "</",
            "<a",
            "&",
            "&#;",
            "<é>",
            "&é;",
            "<!--",
            "</script",
            "<li><p",
            "<a href",
            "<a href=\"é",
        ] {
            html_to_text(html);
        }
        let deep = "<ul><li>".repeat(50_000);
        assert!(html_to_text(&deep).len() < 3_000_000);
    }
}
