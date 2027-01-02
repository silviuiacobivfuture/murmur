//! Takes all formats that a program offers, to put them back later just as they were.

use std::time::{Duration, Instant};

use super::MAX_BYTES;
use crate::DesktopError;

/// The Human waits for the paste meanwhile.
const LONGEST: Duration = Duration::from_secs(2);

/// Who asks for one of these on X11 makes the program do something, or gets nothing that is
/// still right later: a list that murmur makes itself, or the number of something on the screen.
const NO_CONTENTS: &[&str] = &[
    "BACKGROUND",
    "BITMAP",
    "COLORMAP",
    "DELETE",
    "DRAWABLE",
    "FOREGROUND",
    "INSERT_PROPERTY",
    "INSERT_SELECTION",
    "MULTIPLE",
    "PIXMAP",
    "SAVE_TARGETS",
    "TARGETS",
    "TIMESTAMP",
];

const PNG: &str = "image/png";

/// A picture is often offered in ten formats, which are all made anew when somebody asks. With
/// the PNG, the others can be left out if they are too many.
fn is_other_picture(name: &str) -> bool {
    name.starts_with("image/") && name != PNG && name != "image/svg+xml"
}

/// `get` returns the contents in one format and their size, and may take as long as it is told.
/// Returns them in the order of `names`.
pub(super) fn of<T>(
    names: &[String],
    mut get: impl FnMut(&str, Duration) -> Result<Option<(T, usize)>, DesktopError>,
) -> Result<Vec<T>, DesktopError> {
    let begun = Instant::now();
    let has_png = names.iter().any(|name| name == PNG);
    let is_spare = |name: &str| has_png && is_other_picture(name);
    let mut order: Vec<_> = names.iter().enumerate().collect();
    order.retain(|(_, name)| !NO_CONTENTS.contains(&name.as_str()));
    order.sort_by_key(|(_, name)| is_spare(name));

    let (mut found, mut size) = (Vec::new(), 0);
    for (place, name) in order {
        let left = LONGEST.saturating_sub(begun.elapsed());
        let result = match left.is_zero() {
            true => Err(DesktopError::ClipboardTimeout),
            false => get(name, left),
        };
        let result = result.and_then(|contents| {
            let more = contents.as_ref().map_or(0, |(_, more)| *more);
            size += more;
            match size > MAX_BYTES {
                true => Err(DesktopError::ClipboardTooLarge),
                false => Ok(contents),
            }
        });
        match result {
            Ok(Some((contents, _))) => found.push((place, contents)),
            // It offered more than it has.
            Ok(None) => {}
            Err(_) if is_spare(name) => break,
            Err(error) => return Err(error),
        }
    }
    found.sort_by_key(|(place, _)| *place);
    Ok(found.into_iter().map(|(_, contents)| contents).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn all_contents_are_kept_in_their_order_and_nothing_is_triggered() {
        let offered = names(&[
            "TARGETS",
            "image/bmp",
            "DELETE",
            "image/png",
            "text/html",
            "x/y",
        ]);
        let all = of(&offered, |name, _| Ok(Some((name.to_owned(), 1)))).unwrap();
        assert_eq!(all, ["image/bmp", "image/png", "text/html", "x/y"]);
    }

    #[test]
    fn what_is_too_large_is_an_error_but_a_spare_picture_is_not() {
        let large = |wanted: &'static str| {
            move |name: &str, _| {
                let size = if name == wanted { MAX_BYTES + 1 } else { 1 };
                Ok(Some((name.to_owned(), size)))
            }
        };
        let offered = names(&["image/bmp", "image/png", "text/html"]);
        let all = of(&offered, large("image/bmp")).unwrap();
        assert_eq!(all, ["image/png", "text/html"]);
        for bad in ["image/png", "text/html"] {
            assert!(matches!(
                of(&offered, large(bad)),
                Err(DesktopError::ClipboardTooLarge)
            ));
        }
        // Without a PNG, no picture is spare.
        let only = names(&["image/bmp"]);
        assert!(of(&only, large("image/bmp")).is_err());
    }
}
