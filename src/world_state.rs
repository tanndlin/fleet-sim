use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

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
    Docked {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DockCargo {
    pub location: LocationIndex,
    pub destination: LocationIndex,
    pub quantity: u64,
}

impl WorldState {
    /// Raises an existing entry in place, so entries stay in the order they were first added.
    pub fn add_dock_cargo(&mut self, cargo: DockCargo) {
        match self
            .cargo
            .iter_mut()
            .find(|c| c.location == cargo.location && c.destination == cargo.destination)
        {
            Some(entry) => entry.quantity = entry.quantity.saturating_add(cargo.quantity),
            None => self.cargo.push(cargo),
        }
    }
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

    /// In a real API this fn would take in `LocationIndex`s so its on the caller to enforce checked indices
    fn dock_cargo(location: usize, destination: usize, quantity: u64) -> DockCargo {
        DockCargo {
            location: LocationIndex(location),
            destination: LocationIndex(destination),
            quantity,
        }
    }

    #[test]
    fn add_dock_cargo_keeps_insertion_order() {
        let mut state = WorldState {
            tick: Tick(0),
            vessels: BTreeMap::new(),
            cargo: Vec::new(),
        };
        state.add_dock_cargo(dock_cargo(0, 2, 1));
        state.add_dock_cargo(dock_cargo(0, 1, 1));
        state.add_dock_cargo(dock_cargo(1, 2, 3));
        state.add_dock_cargo(dock_cargo(0, 2, 2));
        assert_eq!(
            state.cargo,
            vec![
                dock_cargo(0, 2, 3),
                dock_cargo(0, 1, 1),
                dock_cargo(1, 2, 3)
            ]
        );
    }

    #[test]
    fn docked_vessel_format() {
        let vessel = Vessel {
            state: VesselState::Docked {
                location: LocationIndex(1),
            },
            cargo: Vec::new(),
        };
        assert_eq!(
            serde_json::to_string(&vessel).unwrap(),
            r#"{"state":"docked","location":1,"cargo":[]}"#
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
