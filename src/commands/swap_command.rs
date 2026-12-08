use serde::Deserialize;

use crate::commands::check_destination;
use crate::error::Error;
use crate::util::{Checked, LocationIndex, Unchecked};

#[derive(Debug, PartialEq, Deserialize)]
#[serde(
    deny_unknown_fields,
    bound(deserialize = "LocationIndex<State>: Deserialize<'de>")
)]
pub struct SwapCommand<State = Unchecked> {
    pub vessel_id: String,
    pub load_destination: LocationIndex<State>,
    pub unload_destination: LocationIndex<State>,
}

impl SwapCommand {
    /// Checks `load_destination` first.
    pub fn check(self, locations: usize) -> Result<SwapCommand<Checked>, Error> {
        Ok(SwapCommand {
            vessel_id: self.vessel_id,
            load_destination: check_destination(self.load_destination, locations)?,
            unload_destination: check_destination(self.unload_destination, locations)?,
        })
    }
}
