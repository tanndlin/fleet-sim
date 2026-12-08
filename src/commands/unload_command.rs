use serde::Deserialize;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnloadCommand {
    pub vessel_id: String,
    pub destination: usize,
}
