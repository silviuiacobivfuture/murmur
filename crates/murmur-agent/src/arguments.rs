//! What Claude gives to a tool.

use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::AgentError;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NoArguments {}

pub(crate) fn parse<T: DeserializeOwned>(arguments: Map<String, Value>) -> Result<T, AgentError> {
    serde_json::from_value(Value::Object(arguments))
        .map_err(|error| AgentError::Arguments(error.to_string()))
}
