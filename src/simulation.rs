use std::collections::BTreeMap;

use crate::commands::{
    DockCommand, InitCommand, SetDestinationCommand, TickCommand, UndockCommand,
};
use crate::util::{LocationIndex, Tick};
use crate::world_state::{DockCargo, Vessel, VesselState, WorldState};

pub struct Simulation {
    travel_times: Vec<Vec<Tick>>,
    #[expect(dead_code, reason = "read by dock operations")]
    dock_throughput: Vec<u32>,
    committed: WorldState,
    planned: WorldState,
}

impl TryFrom<InitCommand> for Simulation {
    type Error = String;

    fn try_from(command: InitCommand) -> Result<Self, Self::Error> {
        let InitCommand {
            travel_times,
            dock_throughput,
            vessels,
            cargo_manifest,
        } = command;
        validate_travel_times(&travel_times)?;
        if dock_throughput.len() != travel_times.len() {
            return Err(format!(
                "dock_throughput must have {} entries",
                travel_times.len()
            ));
        }

        let mut states = BTreeMap::new();
        for vessel in vessels {
            if vessel.location.0 >= travel_times.len() {
                return Err(format!(
                    "vessel {} location {} is out of range",
                    vessel.id, vessel.location.0
                ));
            }
            if states.contains_key(&vessel.id) {
                return Err(format!("duplicate vessel id {}", vessel.id));
            }
            states.insert(
                vessel.id,
                Vessel {
                    state: VesselState::Idle {
                        location: vessel.location,
                    },
                    cargo: Vec::new(),
                },
            );
        }

        validate_cargo_manifest(&cargo_manifest, travel_times.len())?;

        let mut committed = WorldState {
            tick: Tick(0),
            vessels: states,
            cargo: Vec::new(),
        };
        for cargo in cargo_manifest {
            committed.add_dock_cargo(cargo);
        }
        Ok(Self {
            travel_times,
            dock_throughput,
            planned: committed.clone(),
            committed,
        })
    }
}

impl Simulation {
    pub fn state(&self) -> &WorldState {
        &self.planned
    }

    pub fn set_destination(
        &mut self,
        command: SetDestinationCommand,
    ) -> Result<&WorldState, String> {
        let SetDestinationCommand {
            vessel_id,
            destination,
        } = command;

        let location = match self.committed.vessels.get(&vessel_id).map(|v| v.state) {
            None => return Err(format!("unknown vessel {vessel_id}")),
            Some(VesselState::Docked { .. }) => {
                return Err(format!("vessel {vessel_id} is docked"));
            }
            Some(VesselState::Transit { .. }) => {
                return Err(format!("vessel {vessel_id} is not idle"));
            }
            Some(VesselState::Idle { location }) => location,
        };
        if destination.0 >= self.travel_times.len() {
            return Err(format!("destination {} is out of range", destination.0));
        }
        if destination == location {
            self.plan_state(&vessel_id, VesselState::Idle { location });
            return Ok(&self.planned);
        }

        let travel_time = self.travel_times[location.0][destination.0];
        let arrives_at_tick = self
            .committed
            .tick
            .0
            .checked_add(travel_time.0)
            .map(Tick)
            .ok_or_else(|| format!("arrival tick for vessel {vessel_id} overflows"))?;

        self.plan_state(
            &vessel_id,
            VesselState::Transit {
                from: location,
                to: destination,
                arrives_at_tick,
            },
        );
        Ok(&self.planned)
    }

    pub fn dock(&mut self, command: DockCommand) -> Result<&WorldState, String> {
        let DockCommand { vessel_id } = command;
        let location = self.stationary_location(&vessel_id)?;
        self.plan_state(&vessel_id, VesselState::Docked { location });
        Ok(&self.planned)
    }

    pub fn undock(&mut self, command: UndockCommand) -> Result<&WorldState, String> {
        let UndockCommand { vessel_id } = command;
        let location = self.stationary_location(&vessel_id)?;
        if let Some(VesselState::Transit { .. }) =
            self.planned.vessels.get(&vessel_id).map(|v| v.state)
        {
            return Err(format!("vessel {vessel_id} is in transit"));
        }
        self.plan_state(&vessel_id, VesselState::Idle { location });
        Ok(&self.planned)
    }

    /// The vessel's committed location, if it is idle or docked there.
    fn stationary_location(&self, vessel_id: &str) -> Result<LocationIndex, String> {
        match self.committed.vessels.get(vessel_id).map(|v| v.state) {
            None => Err(format!("unknown vessel {vessel_id}")),
            Some(VesselState::Transit { .. }) => Err(format!("vessel {vessel_id} is in transit")),
            Some(VesselState::Idle { location } | VesselState::Docked { location }) => Ok(location),
        }
    }

    /// A rejected manifest leaves the simulation where it was.
    pub fn tick(&mut self, command: TickCommand) -> Result<&WorldState, String> {
        let TickCommand { cargo_manifest } = command;
        validate_cargo_manifest(&cargo_manifest, self.travel_times.len())?;

        let tick = Tick(self.planned.tick.0 + 1);
        for vessel in self.planned.vessels.values_mut() {
            if let VesselState::Transit {
                to,
                arrives_at_tick,
                ..
            } = vessel.state
                && arrives_at_tick == tick
            {
                vessel.state = VesselState::Idle { location: to };
            }
        }
        for cargo in cargo_manifest {
            self.planned.add_dock_cargo(cargo);
        }
        self.planned.tick = tick;
        self.committed = self.planned.clone();
        Ok(&self.planned)
    }

    /// Keeps the vessel's planned cargo.
    fn plan_state(&mut self, vessel_id: &str, state: VesselState) {
        if let Some(vessel) = self.planned.vessels.get_mut(vessel_id) {
            vessel.state = state;
        }
    }
}

fn validate_travel_times(travel_times: &[Vec<Tick>]) -> Result<(), String> {
    let n = travel_times.len();
    if n == 0 {
        return Err("travel_times must not be empty".to_string());
    }
    if travel_times.iter().any(|row| row.len() != n) {
        return Err("travel_times must be an NxN matrix".to_string());
    }
    for (i, row) in travel_times.iter().enumerate() {
        for (j, &Tick(time)) in row.iter().enumerate() {
            if i == j && time != 0 {
                return Err(format!("travel_times[{i}][{j}] must be 0"));
            }
            if i != j && time == 0 {
                return Err(format!("travel_times[{i}][{j}] must be positive"));
            }
        }
    }
    Ok(())
}

fn validate_cargo_manifest(manifest: &[DockCargo], locations: usize) -> Result<(), String> {
    for (i, cargo) in manifest.iter().enumerate() {
        let (location, destination) = (cargo.location.0, cargo.destination.0);
        if location >= locations {
            return Err(format!(
                "cargo_manifest[{i}] location {location} is out of range"
            ));
        }
        if destination >= locations {
            return Err(format!(
                "cargo_manifest[{i}] destination {destination} is out of range"
            ));
        }
        if destination == location {
            return Err(format!(
                "cargo_manifest[{i}] destination must differ from location"
            ));
        }
        if cargo.quantity == 0 {
            return Err(format!("cargo_manifest[{i}] quantity must be positive"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod test {
    use serde_json::{Value, json};

    use super::*;

    fn init(parameters: Value) -> Result<Simulation, String> {
        Simulation::try_from(serde_json::from_value::<InitCommand>(parameters).unwrap())
    }

    fn two_vessels() -> Simulation {
        init(json!({
            "travel_times": [[0, 4, 7], [4, 0, 3], [7, 3, 0]],
            "dock_throughput": [1, 1, 1],
            "vessels": [{"id": "v1", "location": 0}, {"id": "v2", "location": 2}],
        }))
        .unwrap()
    }

    fn send(sim: &mut Simulation, id: &str, destination: usize) -> Result<WorldState, String> {
        sim.set_destination(SetDestinationCommand {
            vessel_id: id.to_string(),
            destination: LocationIndex(destination),
        })
        .cloned()
    }

    fn vessel(sim: &Simulation, id: &str) -> VesselState {
        sim.state().vessels[id].state
    }

    fn idle(location: usize) -> VesselState {
        VesselState::Idle {
            location: LocationIndex(location),
        }
    }

    fn dock(sim: &mut Simulation, id: &str) -> Result<WorldState, String> {
        sim.dock(DockCommand {
            vessel_id: id.to_string(),
        })
        .cloned()
    }

    fn undock(sim: &mut Simulation, id: &str) -> Result<WorldState, String> {
        sim.undock(UndockCommand {
            vessel_id: id.to_string(),
        })
        .cloned()
    }

    /// Docks the vessel and commits it.
    fn docked_sim(id: &str) -> Simulation {
        let mut sim = two_vessels();
        dock(&mut sim, id).unwrap();
        sim.tick(TickCommand::default()).unwrap();
        sim
    }

    fn docked(location: usize) -> VesselState {
        VesselState::Docked {
            location: LocationIndex(location),
        }
    }

    fn transit(from: usize, to: usize, arrives_at_tick: u64) -> VesselState {
        VesselState::Transit {
            from: LocationIndex(from),
            to: LocationIndex(to),
            arrives_at_tick: Tick(arrives_at_tick),
        }
    }

    fn init_error(parameters: Value) -> String {
        init(parameters).err().unwrap()
    }

    #[test]
    fn init_starts_all_vessels_idle_at_tick_0() {
        let sim = two_vessels();
        assert_eq!(sim.state().tick, Tick(0));
        assert_eq!(vessel(&sim, "v1"), idle(0));
        assert_eq!(vessel(&sim, "v2"), idle(2));
    }

    #[test]
    fn init_rejects_empty_travel_times() {
        assert_eq!(
            init_error(json!({"travel_times": [], "dock_throughput": [], "vessels": []})),
            "travel_times must not be empty"
        );
    }

    #[test]
    fn init_rejects_non_square_travel_times() {
        assert_eq!(
            init_error(
                json!({"travel_times": [[0, 1], [1]], "dock_throughput": [1, 1], "vessels": []})
            ),
            "travel_times must be an NxN matrix"
        );
    }

    #[test]
    fn init_rejects_nonzero_diagonal() {
        assert_eq!(
            init_error(
                json!({"travel_times": [[0, 1], [1, 2]], "dock_throughput": [1, 1], "vessels": []})
            ),
            "travel_times[1][1] must be 0"
        );
    }

    #[test]
    fn init_rejects_zero_off_diagonal() {
        assert_eq!(
            init_error(
                json!({"travel_times": [[0, 0], [1, 0]], "dock_throughput": [1, 1], "vessels": []})
            ),
            "travel_times[0][1] must be positive"
        );
    }

    #[test]
    fn init_rejects_duplicate_vessel_id() {
        assert_eq!(
            init_error(json!({
                "travel_times": [[0, 1], [1, 0]],
                "dock_throughput": [1, 1],
                "vessels": [{"id": "v1", "location": 0}, {"id": "v1", "location": 1}],
            })),
            "duplicate vessel id v1"
        );
    }

    #[test]
    fn init_rejects_vessel_location_out_of_range() {
        assert_eq!(
            init_error(json!({
                "travel_times": [[0, 1], [1, 0]],
                "dock_throughput": [1, 1],
                "vessels": [{"id": "v1", "location": 2}],
            })),
            "vessel v1 location 2 is out of range"
        );
    }

    fn init_with_manifest(manifest: Value) -> Result<Simulation, String> {
        let mut parameters = json!({
            "travel_times": [[0, 1], [1, 0]],
            "dock_throughput": [1, 1],
            "vessels": [],
        });
        parameters["cargo_manifest"] = manifest;
        init(parameters)
    }

    #[test]
    fn init_rejects_dock_throughput_length_mismatch() {
        assert_eq!(
            init_error(json!({
                "travel_times": [[0, 1], [1, 0]],
                "dock_throughput": [1],
                "vessels": [],
            })),
            "dock_throughput must have 2 entries"
        );
    }

    #[test]
    fn init_without_manifest_has_no_dock_cargo() {
        assert_eq!(two_vessels().state().cargo, Vec::new());
    }

    #[test]
    fn init_adds_manifest_to_docks_in_order() {
        let sim = init_with_manifest(json!([
            {"location": 0, "destination": 1, "quantity": 2},
            {"location": 1, "destination": 0, "quantity": 1},
            {"location": 0, "destination": 1, "quantity": 3},
        ]))
        .unwrap();
        assert_eq!(
            serde_json::to_value(&sim.state().cargo).unwrap(),
            json!([
                {"location": 0, "destination": 1, "quantity": 5},
                {"location": 1, "destination": 0, "quantity": 1},
            ])
        );
        assert_eq!(sim.committed, sim.planned);
    }

    #[test]
    fn init_rejects_manifest_location_out_of_range() {
        assert_eq!(
            init_with_manifest(json!([
                {"location": 0, "destination": 1, "quantity": 1},
                {"location": 2, "destination": 1, "quantity": 1},
            ]))
            .err()
            .unwrap(),
            "cargo_manifest[1] location 2 is out of range"
        );
    }

    #[test]
    fn init_rejects_manifest_destination_out_of_range() {
        assert_eq!(
            init_with_manifest(json!([{"location": 0, "destination": 2, "quantity": 1}]))
                .err()
                .unwrap(),
            "cargo_manifest[0] destination 2 is out of range"
        );
    }

    #[test]
    fn init_rejects_manifest_destination_at_location() {
        assert_eq!(
            init_with_manifest(json!([{"location": 1, "destination": 1, "quantity": 1}]))
                .err()
                .unwrap(),
            "cargo_manifest[0] destination must differ from location"
        );
    }

    #[test]
    fn init_rejects_manifest_zero_quantity() {
        assert_eq!(
            init_with_manifest(json!([{"location": 0, "destination": 1, "quantity": 0}]))
                .err()
                .unwrap(),
            "cargo_manifest[0] quantity must be positive"
        );
    }

    #[test]
    fn set_destination_plans_transit() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 2).unwrap();
        assert_eq!(vessel(&sim, "v1"), transit(0, 2, 7));
        assert_eq!(sim.committed.vessels["v1"].state, idle(0));
    }

    #[test]
    fn set_destination_overrides_plan_in_same_tick() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 2).unwrap();
        send(&mut sim, "v1", 1).unwrap();
        assert_eq!(vessel(&sim, "v1"), transit(0, 1, 4));
    }

    #[test]
    fn set_destination_arrival_counts_from_current_tick() {
        let mut sim = two_vessels();
        sim.tick(TickCommand::default()).unwrap();
        sim.tick(TickCommand::default()).unwrap();
        send(&mut sim, "v2", 1).unwrap();
        assert_eq!(vessel(&sim, "v2"), transit(2, 1, 5));
    }

    #[test]
    fn set_destination_rejects_unknown_vessel() {
        let mut sim = two_vessels();
        assert_eq!(send(&mut sim, "v9", 1).unwrap_err(), "unknown vessel v9");
    }

    #[test]
    fn set_destination_rejects_vessel_in_transit() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(
            send(&mut sim, "v1", 2).unwrap_err(),
            "vessel v1 is not idle"
        );
    }

    #[test]
    fn set_destination_rejects_destination_out_of_range() {
        let mut sim = two_vessels();
        assert_eq!(
            send(&mut sim, "v1", 3).unwrap_err(),
            "destination 3 is out of range"
        );
    }

    #[test]
    fn set_destination_to_current_location_is_noop() {
        let mut sim = two_vessels();
        let before = sim.state().clone();
        assert_eq!(send(&mut sim, "v1", 0).unwrap(), before);
    }

    #[test]
    fn set_destination_to_current_location_cancels_plan() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 2).unwrap();
        send(&mut sim, "v1", 0).unwrap();
        assert_eq!(vessel(&sim, "v1"), idle(0));
    }

    #[test]
    fn set_destination_rejects_arrival_tick_overflow() {
        let mut sim = init(json!({
            "travel_times": [[0, u64::MAX], [1, 0]],
            "dock_throughput": [1, 1],
            "vessels": [{"id": "v1", "location": 0}],
        }))
        .unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(
            send(&mut sim, "v1", 1).unwrap_err(),
            "arrival tick for vessel v1 overflows"
        );
    }

    #[test]
    fn failed_set_destination_leaves_state_unchanged() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        let before = sim.state().clone();
        send(&mut sim, "v1", 3).unwrap_err();
        send(&mut sim, "v9", 0).unwrap_err();
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn tick_keeps_vessel_in_transit_until_arrival() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        for tick in 1..4 {
            assert_eq!(sim.tick(TickCommand::default()).unwrap().tick, Tick(tick));
            assert_eq!(vessel(&sim, "v1"), transit(0, 1, 4));
        }
    }

    #[test]
    fn tick_makes_vessel_idle_on_arrival_tick() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        for _ in 0..4 {
            sim.tick(TickCommand::default()).unwrap();
        }
        assert_eq!(sim.state().tick, Tick(4));
        assert_eq!(vessel(&sim, "v1"), idle(1));
    }

    #[test]
    fn tick_leaves_idle_vessels_idle() {
        let mut sim = two_vessels();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(vessel(&sim, "v2"), idle(2));
    }

    fn tick_with_manifest(sim: &mut Simulation, manifest: Value) -> Result<WorldState, String> {
        let mut parameters = json!({});
        parameters["cargo_manifest"] = manifest;
        sim.tick(serde_json::from_value(parameters).unwrap())
            .cloned()
    }

    #[test]
    fn tick_adds_manifest_to_committed_docks() {
        let mut sim = two_vessels();
        let state = tick_with_manifest(
            &mut sim,
            json!([
                {"location": 0, "destination": 2, "quantity": 1},
                {"location": 0, "destination": 1, "quantity": 1},
            ]),
        )
        .unwrap();
        assert_eq!(state.tick, Tick(1));
        assert_eq!(
            serde_json::to_value(&state.cargo).unwrap(),
            json!([
                {"location": 0, "destination": 2, "quantity": 1},
                {"location": 0, "destination": 1, "quantity": 1},
            ])
        );
        assert_eq!(sim.committed, state);
    }

    #[test]
    fn tick_manifest_adds_to_existing_dock_cargo() {
        let mut sim = two_vessels();
        tick_with_manifest(
            &mut sim,
            json!([{"location": 0, "destination": 2, "quantity": 1}]),
        )
        .unwrap();
        let state = tick_with_manifest(
            &mut sim,
            json!([
                {"location": 1, "destination": 0, "quantity": 4},
                {"location": 0, "destination": 2, "quantity": 2},
            ]),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&state.cargo).unwrap(),
            json!([
                {"location": 0, "destination": 2, "quantity": 3},
                {"location": 1, "destination": 0, "quantity": 4},
            ])
        );
    }

    #[test]
    fn tick_rejects_invalid_manifest_without_advancing() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        let before = sim.state().clone();
        assert_eq!(
            tick_with_manifest(
                &mut sim,
                json!([
                    {"location": 0, "destination": 1, "quantity": 1},
                    {"location": 0, "destination": 1, "quantity": 0},
                ]),
            )
            .unwrap_err(),
            "cargo_manifest[1] quantity must be positive"
        );
        assert_eq!(sim.state(), &before);
        assert_eq!(sim.committed.tick, Tick(0));
    }

    #[test]
    fn dock_plans_docked_at_committed_location() {
        let mut sim = two_vessels();
        dock(&mut sim, "v1").unwrap();
        assert_eq!(vessel(&sim, "v1"), docked(0));
        assert_eq!(sim.committed.vessels["v1"].state, idle(0));
    }

    #[test]
    fn tick_commits_dock_and_keeps_vessel_docked() {
        let mut sim = two_vessels();
        dock(&mut sim, "v1").unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(sim.committed.vessels["v1"].state, docked(0));
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(vessel(&sim, "v1"), docked(0));
    }

    #[test]
    fn dock_overrides_planned_transit() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 2).unwrap();
        dock(&mut sim, "v1").unwrap();
        assert_eq!(vessel(&sim, "v1"), docked(0));
    }

    #[test]
    fn set_destination_overrides_planned_dock() {
        let mut sim = two_vessels();
        dock(&mut sim, "v1").unwrap();
        send(&mut sim, "v1", 2).unwrap();
        assert_eq!(vessel(&sim, "v1"), transit(0, 2, 7));
    }

    #[test]
    fn dock_twice_is_noop() {
        let mut sim = two_vessels();
        let first = dock(&mut sim, "v1").unwrap();
        assert_eq!(dock(&mut sim, "v1").unwrap(), first);
    }

    #[test]
    fn dock_on_committed_docked_vessel_is_noop() {
        let mut sim = two_vessels();
        dock(&mut sim, "v1").unwrap();
        let committed = sim.tick(TickCommand::default()).unwrap().clone();
        assert_eq!(dock(&mut sim, "v1").unwrap(), committed);
    }

    #[test]
    fn dock_rejects_unknown_vessel() {
        let mut sim = two_vessels();
        assert_eq!(dock(&mut sim, "v9").unwrap_err(), "unknown vessel v9");
    }

    #[test]
    fn dock_rejects_vessel_in_transit() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(dock(&mut sim, "v1").unwrap_err(), "vessel v1 is in transit");
    }

    #[test]
    fn set_destination_rejects_docked_vessel() {
        let mut sim = two_vessels();
        dock(&mut sim, "v1").unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(send(&mut sim, "v1", 2).unwrap_err(), "vessel v1 is docked");
    }

    #[test]
    fn undock_plans_idle_at_committed_location() {
        let mut sim = docked_sim("v1");
        undock(&mut sim, "v1").unwrap();
        assert_eq!(vessel(&sim, "v1"), idle(0));
        assert_eq!(sim.committed.vessels["v1"].state, docked(0));
    }

    #[test]
    fn tick_commits_undock() {
        let mut sim = docked_sim("v1");
        undock(&mut sim, "v1").unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(sim.committed.vessels["v1"].state, idle(0));
    }

    #[test]
    fn undock_after_dock_in_same_tick_cancels_dock() {
        let mut sim = two_vessels();
        dock(&mut sim, "v1").unwrap();
        undock(&mut sim, "v1").unwrap();
        assert_eq!(vessel(&sim, "v1"), idle(0));
    }

    #[test]
    fn dock_after_undock_in_same_tick_cancels_undock() {
        let mut sim = docked_sim("v1");
        undock(&mut sim, "v1").unwrap();
        dock(&mut sim, "v1").unwrap();
        assert_eq!(vessel(&sim, "v1"), docked(0));
    }

    #[test]
    fn undock_twice_is_noop() {
        let mut sim = docked_sim("v1");
        let first = undock(&mut sim, "v1").unwrap();
        assert_eq!(undock(&mut sim, "v1").unwrap(), first);
    }

    #[test]
    fn undock_idle_vessel_is_noop() {
        let mut sim = two_vessels();
        let before = sim.state().clone();
        assert_eq!(undock(&mut sim, "v1").unwrap(), before);
    }

    #[test]
    fn undock_rejects_unknown_vessel() {
        let mut sim = two_vessels();
        assert_eq!(undock(&mut sim, "v9").unwrap_err(), "unknown vessel v9");
    }

    #[test]
    fn undock_rejects_committed_transit() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(
            undock(&mut sim, "v1").unwrap_err(),
            "vessel v1 is in transit"
        );
    }

    #[test]
    fn undock_rejects_planned_transit() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        let before = sim.state().clone();
        assert_eq!(
            undock(&mut sim, "v1").unwrap_err(),
            "vessel v1 is in transit"
        );
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn set_destination_rejects_vessel_undocking_this_tick() {
        let mut sim = docked_sim("v1");
        undock(&mut sim, "v1").unwrap();
        assert_eq!(send(&mut sim, "v1", 2).unwrap_err(), "vessel v1 is docked");
    }

    #[test]
    fn vessel_can_be_commanded_on_arrival_tick() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        for _ in 0..4 {
            sim.tick(TickCommand::default()).unwrap();
        }
        send(&mut sim, "v1", 2).unwrap();
        assert_eq!(vessel(&sim, "v1"), transit(1, 2, 7));
    }
}
