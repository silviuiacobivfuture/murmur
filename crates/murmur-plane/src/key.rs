use std::fmt;

use crate::PlaneError;

const LONGEST: usize = 512;

/// The key that Plane gives a person or a bot for its API. It is a secret: it is
/// never shown, not even by `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl ApiKey {
    /// Takes the key as Plane showed it. Spaces around it are left out.
    pub fn new(typed: &str) -> Result<Self, PlaneError> {
        let key = typed.trim();
        let is_valid = !key.is_empty()
            && key.len() <= LONGEST
            && key.bytes().all(|byte| byte.is_ascii_graphic());
        if is_valid {
            Ok(Self(key.into()))
        } else {
            Err(PlaneError::KeyForm)
        }
    }

    /// Only for the header of a request.
    pub(crate) fn secret(&self) -> &str {
        &self.0
    }

    /// Takes the key out of a text that came from outside.
    pub(crate) fn hide(&self, text: &str) -> String {
        text.replace(&self.0, "(key)")
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(hidden)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_checked_and_never_shown() {
        let key = ApiKey::new(" plane_api_1a2b \n").unwrap();
        assert_eq!(key.secret(), "plane_api_1a2b");
        assert_eq!(format!("{key:?}"), "ApiKey(hidden)");
        assert_eq!(key.hide("bad plane_api_1a2b!"), "bad (key)!");
        for bad in ["", "a b", "a\r\nX-Other: 1", "ключ", &"x".repeat(600)] {
            assert_eq!(ApiKey::new(bad), Err(PlaneError::KeyForm));
        }
    }
}
