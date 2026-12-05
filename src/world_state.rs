use std::collections::BTreeMap;

use serde::Serialize;

use crate::util::{LocationIndex, Tick};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorldState {
    pub tick: Tick,
    pub vessels: BTreeMap<String, VesselState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum VesselState {
    Idle {
        location: LocationIndex,
    },
    Transit {
        from: LocationIndex,
        to: LocationIndex,
        arrives_at_tick: Tick,
    },
}
