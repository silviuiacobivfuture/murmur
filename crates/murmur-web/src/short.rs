//! Makes scripts and styles smaller for a phone.

/// Without comments and indentation.
pub(crate) fn without_comments(script: &str) -> String {
    let is_kept = |line: &&str| !line.starts_with("//") || line.contains("License");
    let lines = script.split_inclusive('\n');
    lines
        .map(|line| line.trim_start_matches(' '))
        .filter(is_kept)
        .collect()
}

/// Without comments, and without spaces that mean nothing.
pub(crate) fn short_style(style: &str) -> String {
    let style = without_style_comments(style).replace('\n', "");
    [
        (" {", "{"),
        ("{ ", "{"),
        (" }", "}"),
        (": ", ":"),
        ("; ", ";"),
        (", ", ","),
        (" > ", ">"),
        (";}", "}"),
    ]
    .iter()
    .fold(style, |style, (long, short)| style.replace(long, short))
}

fn without_style_comments(style: &str) -> String {
    let mut kept = String::new();
    let mut rest = style;
    while let Some((before, after)) = rest.split_once("/*") {
        kept.push_str(before);
        rest = after.split_once("*/").map_or("", |(_, after)| after);
    }
    kept.push_str(rest);
    let lines = kept.lines().map(str::trim_start);
    lines
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
        .replace("; }", "}")
        .replace("; ", ";")
        .replace(" { ", "{")
        .replace(" {\n", "{\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_lose_only_spaces_that_mean_nothing() {
        let style =
            "/* Why. */\n.a :hover, .b { top: 0; left: 1px; }\n@media x {\n  .c { top: 0; }\n}\n";
        let kept = ".a :hover, .b{top: 0;left: 1px}\n@media x{\n.c{top: 0}\n}";
        assert_eq!(without_style_comments(style), kept);
    }
}
