//! Shows what a tool was given.

use serde_json::Value;

/// What a tool was given, one line for each field, so that it can be read even
/// if it is cut.
pub(super) fn input(input: &Value) -> String {
    let show = |value: &Value| match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let Value::Object(fields) = input else {
        return match input {
            Value::Null => String::new(),
            other => show(other),
        };
    };
    let lines = fields.iter().map(|(name, value)| {
        let value = show(value);
        let space = if value.contains('\n') { '\n' } else { ' ' };
        format!("{name}:{space}{value}")
    });
    lines.collect::<Vec<_>>().join("\n")
}
