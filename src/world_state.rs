use std::collections::BTreeMap;

use serde::Serialize;

use crate::util::{LocationIndex, Tick};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorldState {
    pub tick: Tick,
    pub vessels: BTreeMap<String, Vessel>,
    pub cargo: Vec<DockCargo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Vessel {
    #[serde(flatten)]
    pub state: VesselState,
    pub cargo: Vec<Cargo>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Cargo {
    pub destination: LocationIndex,
    pub quantity: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DockCargo {
    pub location: LocationIndex,
    pub destination: LocationIndex,
    pub quantity: u64,
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn vessel_cargo_follows_state_fields() {
        let vessel = Vessel {
            state: VesselState::Idle {
                location: LocationIndex(0),
            },
            cargo: vec![Cargo {
                destination: LocationIndex(2),
                quantity: 1,
            }],
        };
        assert_eq!(
            serde_json::to_string(&vessel).unwrap(),
            r#"{"state":"idle","location":0,"cargo":[{"destination":2,"quantity":1}]}"#
        );
    }

    #[test]
    fn dock_cargo_field_order() {
        let cargo = DockCargo {
            location: LocationIndex(0),
            destination: LocationIndex(2),
            quantity: 1,
        };
        assert_eq!(
            serde_json::to_string(&cargo).unwrap(),
            r#"{"location":0,"destination":2,"quantity":1}"#
        );
    }
}
