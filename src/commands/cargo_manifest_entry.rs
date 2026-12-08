use serde::Deserialize;

/// Locations are unchecked until the simulation turns this into a `DockCargo`.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CargoManifestEntry {
    pub location: usize,
    pub destination: usize,
    pub quantity: u64,
}
