//! JSON that keeps the order of its parts, since people read and compare the files that
//! murmur changes here.

use std::fmt;

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{MapAccess, SeqAccess, Visitor},
};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Ordered {
    /// No list and no object.
    One(Value),
    List(Vec<Self>),
    Object(Vec<(String, Self)>),
}

impl Ordered {
    pub(super) fn empty() -> Self {
        Self::Object(Vec::new())
    }

    /// The part with this name, which is `new` if there was none. `None` if this is no
    /// object.
    pub(super) fn part(&mut self, name: &str, new: Self) -> Option<&mut Self> {
        let Self::Object(parts) = self else {
            return None;
        };
        let at = parts.iter().position(|(known, _)| known == name);
        let at = at.unwrap_or_else(|| {
            parts.push((name.to_owned(), new));
            parts.len() - 1
        });
        parts.get_mut(at).map(|(_, part)| part)
    }
}

impl Serialize for Ordered {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::One(value) => value.serialize(serializer),
            Self::List(all) => serializer.collect_seq(all),
            Self::Object(parts) => {
                serializer.collect_map(parts.iter().map(|(name, part)| (name, part)))
            }
        }
    }
}

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reads;

        impl<'de> Visitor<'de> for Reads {
            type Value = Ordered;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("JSON")
            }

            fn visit_bool<E>(self, value: bool) -> Result<Ordered, E> {
                Ok(Ordered::One(value.into()))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Ordered, E> {
                Ok(Ordered::One(value.into()))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Ordered, E> {
                Ok(Ordered::One(value.into()))
            }

            fn visit_f64<E>(self, value: f64) -> Result<Ordered, E> {
                Ok(Ordered::One(value.into()))
            }

            fn visit_str<E>(self, value: &str) -> Result<Ordered, E> {
                Ok(Ordered::One(value.into()))
            }

            fn visit_unit<E>(self) -> Result<Ordered, E> {
                Ok(Ordered::One(Value::Null))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Ordered, A::Error> {
                let mut all = Vec::new();
                while let Some(one) = seq.next_element()? {
                    all.push(one);
                }
                Ok(Ordered::List(all))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
                let mut parts = Vec::new();
                while let Some(part) = map.next_entry()? {
                    parts.push(part);
                }
                Ok(Ordered::Object(parts))
            }
        }

        deserializer.deserialize_any(Reads)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_file_stays_as_it_was() {
        let text = r#"{"z":1,"a":{"y":[true,null,-2.5,"ä"],"b":{}},"m":"x"}"#;
        let read: Ordered = serde_json::from_str(text).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), text);
    }

    #[test]
    fn a_part_is_found_or_made_at_the_end() {
        let mut read: Ordered = serde_json::from_str(r#"{"z":1}"#).unwrap();
        assert!(read.part("a", Ordered::List(Vec::new())).is_some());
        assert_eq!(serde_json::to_string(&read).unwrap(), r#"{"z":1,"a":[]}"#);
        assert!(Ordered::List(Vec::new()).part("a", Ordered::empty()).is_none());
    }
}
