use serde::Deserialize;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetDestinationCommand {
    pub vessel_id: String,
    pub destination: usize,
}
