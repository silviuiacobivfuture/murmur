//! Leaves out what a browser does not need of scripts and styles.

pub(crate) fn without_comments(script: &str) -> String {
    let is_kept = |line: &&str| !line.starts_with("//") || line.contains("License");
    let lines = script.split_inclusive('\n');
    lines
        .map(|line| line.trim_start_matches(' '))
        .filter(is_kept)
        .collect()
}

pub(crate) fn without_style_comments(style: &str) -> String {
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
