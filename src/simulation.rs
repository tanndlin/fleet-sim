use std::collections::BTreeMap;

use crate::commands::{InitCommand, SetDestinationCommand};
use crate::util::Tick;
use crate::world_state::{Vessel, VesselState, WorldState};

pub struct Simulation {
    travel_times: Vec<Vec<Tick>>,
    committed: WorldState,
    planned: WorldState,
}

impl TryFrom<InitCommand> for Simulation {
    type Error = String;

    fn try_from(command: InitCommand) -> Result<Self, Self::Error> {
        let InitCommand {
            travel_times,
            vessels,
        } = command;
        validate_travel_times(&travel_times)?;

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

        let committed = WorldState {
            tick: Tick(0),
            vessels: states,
            cargo: Vec::new(),
        };
        Ok(Self {
            travel_times,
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

    pub fn tick(&mut self) -> &WorldState {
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
        self.planned.tick = tick;
        self.committed = self.planned.clone();
        &self.planned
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

#[cfg(test)]
mod test {
    use serde_json::{Value, json};

    use super::*;
    use crate::util::LocationIndex;

    fn init(parameters: Value) -> Result<Simulation, String> {
        Simulation::try_from(serde_json::from_value::<InitCommand>(parameters).unwrap())
    }

    fn two_vessels() -> Simulation {
        init(json!({
            "travel_times": [[0, 4, 7], [4, 0, 3], [7, 3, 0]],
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
            init_error(json!({"travel_times": [], "vessels": []})),
            "travel_times must not be empty"
        );
    }

    #[test]
    fn init_rejects_non_square_travel_times() {
        assert_eq!(
            init_error(json!({"travel_times": [[0, 1], [1]], "vessels": []})),
            "travel_times must be an NxN matrix"
        );
    }

    #[test]
    fn init_rejects_nonzero_diagonal() {
        assert_eq!(
            init_error(json!({"travel_times": [[0, 1], [1, 2]], "vessels": []})),
            "travel_times[1][1] must be 0"
        );
    }

    #[test]
    fn init_rejects_zero_off_diagonal() {
        assert_eq!(
            init_error(json!({"travel_times": [[0, 0], [1, 0]], "vessels": []})),
            "travel_times[0][1] must be positive"
        );
    }

    #[test]
    fn init_rejects_duplicate_vessel_id() {
        assert_eq!(
            init_error(json!({
                "travel_times": [[0, 1], [1, 0]],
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
                "vessels": [{"id": "v1", "location": 2}],
            })),
            "vessel v1 location 2 is out of range"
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
        sim.tick();
        sim.tick();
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
        sim.tick();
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
            "vessels": [{"id": "v1", "location": 0}],
        }))
        .unwrap();
        sim.tick();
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
            assert_eq!(sim.tick().tick, Tick(tick));
            assert_eq!(vessel(&sim, "v1"), transit(0, 1, 4));
        }
    }

    #[test]
    fn tick_makes_vessel_idle_on_arrival_tick() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        for _ in 0..4 {
            sim.tick();
        }
        assert_eq!(sim.state().tick, Tick(4));
        assert_eq!(vessel(&sim, "v1"), idle(1));
    }

    #[test]
    fn tick_leaves_idle_vessels_idle() {
        let mut sim = two_vessels();
        sim.tick();
        assert_eq!(vessel(&sim, "v2"), idle(2));
    }

    #[test]
    fn vessel_can_be_commanded_on_arrival_tick() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        for _ in 0..4 {
            sim.tick();
        }
        send(&mut sim, "v1", 2).unwrap();
        assert_eq!(vessel(&sim, "v1"), transit(1, 2, 7));
    }
}
