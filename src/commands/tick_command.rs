use serde::Deserialize;

use crate::commands::CargoManifestEntry;

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TickCommand {
    #[serde(default)]
    pub cargo_manifest: Vec<CargoManifestEntry>,
}
