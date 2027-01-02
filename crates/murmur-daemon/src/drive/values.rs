//! The one place where the value of a key for an MCP server is read. A name such as
//! `~!shop-key` stands for a secret of the Human.

use murmur_proto::{ClaudeRefused, McpValue, Secret};
use serde_json::{Map, Value};

/// `held`: the value that is there now.
pub(super) fn read(value: &McpValue, held: Option<&Value>) -> Result<Secret, ClaudeRefused> {
    match value {
        McpValue::Typed(text) => Ok(text.clone()),
        McpValue::Kept => {
            let held = held.and_then(Value::as_str);
            let gone = ClaudeRefused::Server("a value that you kept is not there any more");
            held.map(|text| Secret(text.to_owned())).ok_or(gone)
        }
        // The store for secrets answers here as soon as murmur has one.
        McpValue::Named(name) => Err(ClaudeRefused::Secret(name.clone())),
    }
}

/// All of `env` or `headers`. `was`: the server as it is there now.
pub(super) fn read_all<'a>(
    values: impl IntoIterator<Item = (&'a String, &'a McpValue)>,
    was: Option<&Value>,
) -> Result<Map<String, Value>, ClaudeRefused> {
    let one = |(name, value): (&String, &McpValue)| {
        let held = was.and_then(|was| was.get(name));
        Ok((name.clone(), Value::String(read(value, held)?.0)))
    };
    values.into_iter().map(one).collect()
}
