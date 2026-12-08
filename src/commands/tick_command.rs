use serde::Deserialize;

use crate::world_state::DockCargo;

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TickCommand {
    #[serde(default)]
    pub cargo_manifest: Vec<DockCargo>,
}
