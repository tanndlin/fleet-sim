use serde::Deserialize;

use crate::util::LocationIndex;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetDestinationCommand {
    pub vessel_id: String,
    pub destination: LocationIndex,
}
