use serde::Deserialize;

use crate::commands::CargoManifestEntry;
use crate::error::Error;
use crate::util::{Checked, LocationIndex, Tick, Unchecked};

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
#[serde(
    deny_unknown_fields,
    bound(deserialize = "LocationIndex<State>: Deserialize<'de>")
)]
pub struct VesselInit<State = Unchecked> {
    pub id: String,
    pub location: LocationIndex<State>,
}

impl VesselInit {
    pub fn check(self, locations: usize) -> Result<VesselInit<Checked>, Error> {
        let location =
            self.location
                .check(locations)
                .ok_or_else(|| Error::VesselLocationOutOfRange {
                    vessel_id: self.id.clone(),
                    location: self.location.get(),
                })?;
        Ok(VesselInit {
            id: self.id,
            location,
        })
    }
}
