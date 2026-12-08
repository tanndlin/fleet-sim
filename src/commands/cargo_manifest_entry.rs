use serde::Deserialize;

use crate::error::Error;
use crate::util::{LocationIndex, Unchecked};
use crate::world_state::DockCargo;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CargoManifestEntry {
    pub location: LocationIndex<Unchecked>,
    pub destination: LocationIndex<Unchecked>,
    pub quantity: u64,
}

impl CargoManifestEntry {
    /// `entry` is this entry's position in its manifest, for error messages.
    pub fn check(self, entry: usize, locations: usize) -> Result<DockCargo, Error> {
        let location = self
            .location
            .check(locations)
            .ok_or(Error::ManifestLocationOutOfRange {
                entry,
                location: self.location.get(),
            })?;
        let destination =
            self.destination
                .check(locations)
                .ok_or(Error::ManifestDestinationOutOfRange {
                    entry,
                    destination: self.destination.get(),
                })?;
        if destination == location {
            return Err(Error::ManifestDestinationIsLocation { entry });
        }
        if self.quantity == 0 {
            return Err(Error::ManifestZeroQuantity { entry });
        }
        Ok(DockCargo {
            location,
            destination,
            quantity: self.quantity,
        })
    }
}
