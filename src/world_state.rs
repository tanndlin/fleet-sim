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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DockCargo {
    pub location: LocationIndex,
    pub destination: LocationIndex,
    pub quantity: u64,
}

impl WorldState {
    /// Raises an existing entry in place, so entries stay in the order they were first added.
    /// `None` if the quantity would overflow, leaving the entry unchanged.
    #[must_use]
    pub fn add_dock_cargo(&mut self, cargo: DockCargo) -> Option<()> {
        match self.dock_entry(cargo.location, cargo.destination) {
            Some(i) => {
                let entry = &mut self.cargo[i];
                entry.quantity = entry.quantity.checked_add(cargo.quantity)?;
            }
            None => self.cargo.push(cargo),
        }
        Some(())
    }

    /// Removes one unit, dropping the entry when none are left. `false` if there was none.
    #[must_use]
    pub fn remove_dock_cargo(
        &mut self,
        location: LocationIndex,
        destination: LocationIndex,
    ) -> bool {
        let Some(i) = self.dock_entry(location, destination) else {
            return false;
        };
        self.cargo[i].quantity -= 1;
        if self.cargo[i].quantity == 0 {
            self.cargo.remove(i);
        }
        true
    }

    fn dock_entry(&self, location: LocationIndex, destination: LocationIndex) -> Option<usize> {
        self.cargo
            .iter()
            .position(|c| c.location == location && c.destination == destination)
    }
}

impl Vessel {
    /// Adds one unit, keeping entries in the order they were first added.
    /// `None` if the quantity would overflow, leaving the entry unchanged.
    #[must_use]
    pub fn add_cargo(&mut self, destination: LocationIndex) -> Option<()> {
        match self.entry(destination) {
            Some(i) => self.cargo[i].quantity = self.cargo[i].quantity.checked_add(1)?,
            None => self.cargo.push(Cargo {
                destination,
                quantity: 1,
            }),
        }
        Some(())
    }

    /// Removes one unit, dropping the entry when none are left. `false` if there was none.
    #[must_use]
    pub fn remove_cargo(&mut self, destination: LocationIndex) -> bool {
        let Some(i) = self.entry(destination) else {
            return false;
        };
        self.cargo[i].quantity -= 1;
        if self.cargo[i].quantity == 0 {
            self.cargo.remove(i);
        }
        true
    }

    fn entry(&self, destination: LocationIndex) -> Option<usize> {
        self.cargo.iter().position(|c| c.destination == destination)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn vessel_cargo_follows_state_fields() {
        let vessel = Vessel {
            state: VesselState::Idle {
                location: LocationIndex::assume_checked(0),
            },
            cargo: vec![Cargo {
                destination: LocationIndex::assume_checked(2),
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
            location: LocationIndex::assume_checked(location),
            destination: LocationIndex::assume_checked(destination),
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
        state.add_dock_cargo(dock_cargo(0, 2, 1)).unwrap();
        state.add_dock_cargo(dock_cargo(0, 1, 1)).unwrap();
        state.add_dock_cargo(dock_cargo(1, 2, 3)).unwrap();
        state.add_dock_cargo(dock_cargo(0, 2, 2)).unwrap();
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
    fn add_dock_cargo_rejects_overflow_without_effect() {
        let mut state = WorldState {
            tick: Tick(0),
            vessels: BTreeMap::new(),
            cargo: vec![dock_cargo(0, 2, u64::MAX)],
        };
        assert_eq!(state.add_dock_cargo(dock_cargo(0, 2, 1)), None);
        assert_eq!(state.cargo, vec![dock_cargo(0, 2, u64::MAX)]);
    }

    #[test]
    fn add_cargo_rejects_overflow_without_effect() {
        let mut vessel = Vessel {
            state: VesselState::Idle {
                location: LocationIndex::assume_checked(0),
            },
            cargo: vec![Cargo {
                destination: LocationIndex::assume_checked(1),
                quantity: u64::MAX,
            }],
        };
        assert_eq!(vessel.add_cargo(LocationIndex::assume_checked(1)), None);
        assert_eq!(vessel.cargo[0].quantity, u64::MAX);
    }

    #[test]
    fn docked_vessel_format() {
        let vessel = Vessel {
            state: VesselState::Docked {
                location: LocationIndex::assume_checked(1),
            },
            cargo: Vec::new(),
        };
        assert_eq!(
            serde_json::to_string(&vessel).unwrap(),
            r#"{"state":"docked","location":1,"cargo":[]}"#
        );
    }

    #[test]
    fn remove_dock_cargo_drops_empty_entry_and_readds_at_end() {
        let mut state = WorldState {
            tick: Tick(0),
            vessels: BTreeMap::new(),
            cargo: vec![dock_cargo(0, 2, 2), dock_cargo(0, 1, 1)],
        };
        let (location, destination) = (
            LocationIndex::assume_checked(0),
            LocationIndex::assume_checked(2),
        );
        assert!(state.remove_dock_cargo(location, destination));
        assert_eq!(state.cargo, vec![dock_cargo(0, 2, 1), dock_cargo(0, 1, 1)]);
        assert!(state.remove_dock_cargo(location, destination));
        assert!(!state.remove_dock_cargo(location, destination));
        state.add_dock_cargo(dock_cargo(0, 2, 1)).unwrap();
        assert_eq!(state.cargo, vec![dock_cargo(0, 1, 1), dock_cargo(0, 2, 1)]);
    }

    #[test]
    fn vessel_cargo_add_and_remove_keep_order() {
        let mut vessel = Vessel {
            state: VesselState::Idle {
                location: LocationIndex::assume_checked(0),
            },
            cargo: Vec::new(),
        };
        vessel.add_cargo(LocationIndex::assume_checked(2)).unwrap();
        vessel.add_cargo(LocationIndex::assume_checked(1)).unwrap();
        vessel.add_cargo(LocationIndex::assume_checked(2)).unwrap();
        assert_eq!(
            serde_json::to_value(&vessel.cargo).unwrap(),
            serde_json::json!([
                {"destination": 2, "quantity": 2},
                {"destination": 1, "quantity": 1},
            ])
        );
        assert!(vessel.remove_cargo(LocationIndex::assume_checked(1)));
        assert!(!vessel.remove_cargo(LocationIndex::assume_checked(1)));
        vessel.add_cargo(LocationIndex::assume_checked(1)).unwrap();
        assert_eq!(
            serde_json::to_value(&vessel.cargo).unwrap(),
            serde_json::json!([
                {"destination": 2, "quantity": 2},
                {"destination": 1, "quantity": 1},
            ])
        );
    }

    #[test]
    fn dock_cargo_field_order() {
        let cargo = DockCargo {
            location: LocationIndex::assume_checked(0),
            destination: LocationIndex::assume_checked(2),
            quantity: 1,
        };
        assert_eq!(
            serde_json::to_string(&cargo).unwrap(),
            r#"{"location":0,"destination":2,"quantity":1}"#
        );
    }
}
