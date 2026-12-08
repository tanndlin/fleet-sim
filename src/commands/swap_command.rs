use serde::Deserialize;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwapCommand {
    pub vessel_id: String,
    pub load_destination: usize,
    pub unload_destination: usize,
}
