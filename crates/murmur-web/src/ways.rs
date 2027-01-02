//! Short ways that are seldom needed at the start: a text for the shared clipboard, an
//! agent that goes on, and the long explanation of an error. The page loads them once
//! somebody uses one, see `laterScript` in `page/shell.js`.

use std::sync::LazyLock;

use murmur_proto::{Request, explained};
use serde::Deserialize;

use crate::{
    WebError,
    api::parse,
    respond::{Response, json},
    short::without_comments,
};

/// A module, so that its names stay apart from those of the page. It uses what the page
/// has. Only `start.js`, which tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/ways/text.js"),
    include_str!("../page/ways/going.js"),
    include_str!("../page/ways/explain.js"),
    include_str!("../page/ways/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

/// A text for the shared clipboard, which a phone has no hotkey for.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Clip {
    text: String,
}

impl From<Clip> for Request {
    fn from(Clip { text }: Clip) -> Self {
        Self::CopyText { text }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Explain {
    code: String,
}

/// What `murmur explain` says about a code, or null.
pub(crate) fn explain(body: &[u8]) -> Result<Response, WebError> {
    let Explain { code } = parse(body)?;
    json(&explained(&code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 16_000, "{} bytes", SERVED.len());
    }

    #[test]
    fn a_text_is_all_that_can_be_sent() {
        let clip: Clip = parse(br#"{"text":"https://shop.example"}"#).unwrap();
        let text = "https://shop.example".into();
        assert_eq!(Request::from(clip), Request::CopyText { text });
        assert!(parse::<Clip>(br#"{"text":"a","files":["/etc/passwd"]}"#).is_err());
    }
}
