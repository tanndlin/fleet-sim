use serde::Deserialize;

use crate::util::{LocationIndex, Tick};
use crate::world_state::DockCargo;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitCommand {
    pub travel_times: Vec<Vec<Tick>>,
    pub dock_throughput: Vec<u32>,
    pub vessels: Vec<VesselInit>,
    #[serde(default)]
    pub cargo_manifest: Vec<DockCargo>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VesselInit {
    pub id: String,
    pub location: LocationIndex,
}
