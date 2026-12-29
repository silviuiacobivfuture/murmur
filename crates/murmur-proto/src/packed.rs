//! Values that later versions may add to, inside of entries and messages that
//! can never change their form.

use std::{fmt, marker::PhantomData};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::DeserializeOwned};

/// A value as JSON text. It is kept as it came, so it can be passed on and
/// checked by a version that does not understand it.
pub struct Packed<T> {
    text: String,
    is: PhantomData<fn() -> T>,
}

/// Written by a later version, or no valid value at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotUnderstood;

impl<T: Serialize + DeserializeOwned> Packed<T> {
    pub fn new(value: &T) -> Result<Self, NotUnderstood> {
        let text = serde_json::to_string(value).map_err(|_| NotUnderstood)?;
        Ok(Self::raw(text))
    }

    pub fn read(&self) -> Result<T, NotUnderstood> {
        serde_json::from_str(&self.text).map_err(|_| NotUnderstood)
    }
}

impl<T> Packed<T> {
    /// What came from elsewhere.
    pub fn raw(text: String) -> Self {
        Self {
            text,
            is: PhantomData,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl<T> Clone for Packed<T> {
    fn clone(&self) -> Self {
        Self::raw(self.text.clone())
    }
}

impl<T> PartialEq for Packed<T> {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl<T> Eq for Packed<T> {}

/// Without the text, since it may hold a key.
impl<T> fmt::Debug for Packed<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Packed({} bytes)", self.text.len())
    }
}

impl<T> Serialize for Packed<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

impl<'de, T> Deserialize<'de> for Packed<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::raw)
    }
}
