use serde::Deserialize;

/// Braced (not unit) so it deserializes from `"parameters": {}`.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GetStateCommand {}
