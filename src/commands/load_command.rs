use serde::Deserialize;

use crate::commands::check_destination;
use crate::error::Error;
use crate::util::{Checked, LocationIndex, Unchecked};

#[derive(Debug, PartialEq, Deserialize)]
#[serde(
    deny_unknown_fields,
    bound(deserialize = "LocationIndex<State>: Deserialize<'de>")
)]
pub struct LoadCommand<State = Unchecked> {
    pub vessel_id: String,
    pub destination: LocationIndex<State>,
}

impl LoadCommand {
    pub fn check(self, locations: usize) -> Result<LoadCommand<Checked>, Error> {
        Ok(LoadCommand {
            vessel_id: self.vessel_id,
            destination: check_destination(self.destination, locations)?,
        })
    }
}
