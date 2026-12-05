use serde::Deserialize;

use crate::util::{LocationIndex, Tick};

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitCommand {
    pub travel_times: Vec<Vec<Tick>>,
    pub vessels: Vec<VesselInit>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VesselInit {
    pub id: String,
    pub location: LocationIndex,
}
