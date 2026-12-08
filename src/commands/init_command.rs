use serde::Deserialize;

use crate::commands::CargoManifestEntry;
use crate::util::Tick;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitCommand {
    pub travel_times: Vec<Vec<Tick>>,
    pub dock_throughput: Vec<u32>,
    pub vessels: Vec<VesselInit>,
    #[serde(default)]
    pub cargo_manifest: Vec<CargoManifestEntry>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VesselInit {
    pub id: String,
    pub location: usize,
}
