use std::collections::BTreeMap;

use crate::commands::{
    CargoManifestEntry, DockCommand, GetStateAtCommand, InitCommand, LoadCommand,
    SetDestinationCommand, SwapCommand, TickCommand, UndockCommand, UnloadCommand, VesselInit,
};
use crate::error::Error;
use crate::util::{LocationIndex, Tick};
use crate::world_state::{Cargo, DockCargo, Vessel, VesselState, WorldState};

pub struct Simulation {
    travel_times: Vec<Vec<Tick>>,
    dock_throughput: Vec<u32>,
    committed: WorldState,
    /// Every committed state before `committed`, indexed by tick.
    history: Vec<WorldState>,
    planned: WorldState,
}

impl TryFrom<InitCommand> for Simulation {
    type Error = Error;

    fn try_from(command: InitCommand) -> Result<Self, Self::Error> {
        let InitCommand {
            travel_times,
            dock_throughput,
            vessels,
            cargo_manifest,
        } = command;
        validate_travel_times(&travel_times)?;
        if dock_throughput.len() != travel_times.len() {
            return Err(Error::DockThroughputLength {
                expected: travel_times.len(),
            });
        }
        if let Some(location) = dock_throughput.iter().position(|&t| t == 0) {
            return Err(Error::NonPositiveDockThroughput { location });
        }

        let mut states = BTreeMap::new();
        for vessel in vessels {
            let VesselInit { id, location } = vessel.check(travel_times.len())?;
            if states.contains_key(&id) {
                return Err(Error::DuplicateVesselId(id));
            }
            states.insert(
                id,
                Vessel {
                    state: VesselState::Idle { location },
                    cargo: Vec::new(),
                },
            );
        }

        let cargo_manifest = check_cargo_manifest(cargo_manifest, travel_times.len())?;

        let mut committed = WorldState {
            tick: Tick(0),
            vessels: states,
            cargo: Vec::new(),
        };
        for cargo in cargo_manifest {
            add_dock_cargo(&mut committed, cargo)?;
        }
        Ok(Self {
            travel_times,
            dock_throughput,
            planned: committed.clone(),
            committed,
            history: Vec::new(),
        })
    }
}

impl Simulation {
    pub fn state(&self) -> &WorldState {
        &self.planned
    }

    pub fn state_at(&self, command: GetStateAtCommand) -> Result<&WorldState, Error> {
        let GetStateAtCommand { tick } = command;
        let current = self.committed.tick;
        if tick.0 > current.0 {
            return Err(Error::FutureTick {
                tick: tick.0,
                current: current.0,
            });
        }
        Ok(usize::try_from(tick.0)
            .ok()
            .and_then(|index| self.history.get(index))
            .unwrap_or(&self.committed))
    }

    pub fn set_destination(
        &mut self,
        command: SetDestinationCommand,
    ) -> Result<&WorldState, Error> {
        let SetDestinationCommand {
            vessel_id,
            destination,
        } = command.check(self.locations())?;

        let location = match self.committed.vessels.get(&vessel_id).map(|v| v.state) {
            None => return Err(Error::UnknownVessel(vessel_id)),
            Some(VesselState::Idle { location }) => location,
            Some(_) => return Err(Error::VesselNotIdle(vessel_id)),
        };
        if destination == location {
            self.plan_state(&vessel_id, VesselState::Idle { location });
            return Ok(&self.planned);
        }

        let travel_time = self.travel_times[location.get()][destination.get()];
        let arrives_at_tick = self
            .committed
            .tick
            .0
            .checked_add(travel_time.0)
            .map(Tick)
            .ok_or_else(|| Error::ArrivalOverflow(vessel_id.clone()))?;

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

    pub fn dock(&mut self, command: DockCommand) -> Result<&WorldState, Error> {
        let DockCommand { vessel_id } = command;
        let location = self.stationary_location(&vessel_id, Error::VesselNotIdle)?;
        self.plan_state(&vessel_id, VesselState::Docked { location });
        Ok(&self.planned)
    }

    pub fn undock(&mut self, command: UndockCommand) -> Result<&WorldState, Error> {
        let UndockCommand { vessel_id } = command;
        let location = self.stationary_location(&vessel_id, Error::VesselNotDocked)?;
        if let Some(VesselState::Transit { .. }) =
            self.planned.vessels.get(&vessel_id).map(|v| v.state)
        {
            return Err(Error::VesselNotDocked(vessel_id));
        }
        self.plan_state(&vessel_id, VesselState::Idle { location });
        Ok(&self.planned)
    }

    /// The vessel's committed location, if it is idle or docked there.
    fn stationary_location(
        &self,
        vessel_id: &str,
        in_transit: fn(String) -> Error,
    ) -> Result<LocationIndex, Error> {
        match self.committed.vessels.get(vessel_id).map(|v| v.state) {
            None => Err(Error::UnknownVessel(vessel_id.to_string())),
            Some(VesselState::Transit { .. }) => Err(in_transit(vessel_id.to_string())),
            Some(VesselState::Idle { location } | VesselState::Docked { location }) => Ok(location),
        }
    }

    pub fn load(&mut self, command: LoadCommand) -> Result<&WorldState, Error> {
        let LoadCommand {
            vessel_id,
            destination,
        } = command.check(self.locations())?;
        self.transfer(&vessel_id, Transfer::Load(destination))
    }

    pub fn unload(&mut self, command: UnloadCommand) -> Result<&WorldState, Error> {
        let UnloadCommand {
            vessel_id,
            destination,
        } = command.check(self.locations())?;
        self.transfer(&vessel_id, Transfer::Unload(destination))
    }

    pub fn swap(&mut self, command: SwapCommand) -> Result<&WorldState, Error> {
        let SwapCommand {
            vessel_id,
            load_destination,
            unload_destination,
        } = command.check(self.locations())?;
        self.transfer(
            &vessel_id,
            Transfer::Swap {
                load: load_destination,
                unload: unload_destination,
            },
        )
    }

    /// Builds the next planned state aside, so a rejected transfer has no effect.
    /// Both halves of a swap are checked against the planned state from before it.
    fn transfer(&mut self, vessel_id: &str, transfer: Transfer) -> Result<&WorldState, Error> {
        let location = self.docked_location(vessel_id)?;
        let load = transfer.load();
        let unload = transfer.unload();

        let mut next = self.planned.clone();
        if let Some(destination) = load
            && !next.remove_dock_cargo(location, destination)
        {
            return Err(Error::NoDockCargo {
                location: location.get(),
                destination: destination.get(),
            });
        }
        let vessel = next
            .vessels
            .get_mut(vessel_id)
            .ok_or_else(|| Error::UnknownVessel(vessel_id.to_string()))?;
        if let Some(destination) = unload
            && !vessel.remove_cargo(destination)
        {
            return Err(Error::NoVesselCargo {
                vessel_id: vessel_id.to_string(),
                destination: destination.get(),
            });
        }
        if let Some(destination) = load {
            vessel
                .add_cargo(destination)
                .ok_or_else(|| Error::VesselCargoOverflow {
                    vessel_id: vessel_id.to_string(),
                    destination: destination.get(),
                })?;
        }
        if let Some(destination) = unload
            && destination != location
        {
            add_dock_cargo(
                &mut next,
                DockCargo {
                    location,
                    destination,
                    quantity: 1,
                },
            )?;
        }
        self.check_throughput(&next, location)?;
        self.planned = next;
        Ok(&self.planned)
    }

    /// The vessel's location, if it is docked in both the committed and planned state.
    fn docked_location(&self, vessel_id: &str) -> Result<LocationIndex, Error> {
        let committed = self
            .committed
            .vessels
            .get(vessel_id)
            .ok_or_else(|| Error::UnknownVessel(vessel_id.to_string()))?;
        match (committed.state, self.planned.vessels[vessel_id].state) {
            (VesselState::Docked { location }, VesselState::Docked { .. }) => Ok(location),
            _ => Err(Error::VesselNotDocked(vessel_id.to_string())),
        }
    }

    /// Counts the operations needed to reach `next` from the committed cargo of every vessel docked at `location`.
    fn check_throughput(&self, next: &WorldState, location: LocationIndex) -> Result<(), Error> {
        let operations: u64 = self
            .committed
            .vessels
            .iter()
            .filter(|(_, vessel)| vessel.state == VesselState::Docked { location })
            .map(|(id, vessel)| operations(&vessel.cargo, &next.vessels[id].cargo))
            .sum();
        let throughput = self.dock_throughput[location.get()];
        if operations > u64::from(throughput) {
            return Err(Error::ThroughputExceeded {
                operations,
                throughput,
                location: location.get(),
            });
        }
        Ok(())
    }

    /// A rejected tick leaves the simulation where it was.
    pub fn tick(&mut self, command: TickCommand) -> Result<&WorldState, Error> {
        let TickCommand { cargo_manifest } = command;
        let cargo_manifest = check_cargo_manifest(cargo_manifest, self.locations())?;

        let tick = Tick(
            self.planned
                .tick
                .0
                .checked_add(1)
                .ok_or(Error::TickOverflow)?,
        );
        let mut next = self.planned.clone();
        for vessel in next.vessels.values_mut() {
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
            add_dock_cargo(&mut next, cargo)?;
        }
        next.tick = tick;
        self.planned = next;
        let previous = std::mem::replace(&mut self.committed, self.planned.clone());
        self.history.push(previous);
        Ok(&self.planned)
    }

    fn locations(&self) -> usize {
        self.travel_times.len()
    }

    /// Keeps the vessel's planned cargo.
    fn plan_state(&mut self, vessel_id: &str, state: VesselState) {
        if let Some(vessel) = self.planned.vessels.get_mut(vessel_id) {
            vessel.state = state;
        }
    }
}

/// Fewest operations that turn `from` into `to`, pairing each load with an unload as one swap.
fn operations(from: &[Cargo], to: &[Cargo]) -> u64 {
    let quantity = |cargo: &[Cargo], destination| {
        cargo
            .iter()
            .find(|c| c.destination == destination)
            .map_or(0, |c| c.quantity)
    };
    let loads: u64 = to
        .iter()
        .map(|c| c.quantity.saturating_sub(quantity(from, c.destination)))
        .sum();
    let unloads: u64 = from
        .iter()
        .map(|c| c.quantity.saturating_sub(quantity(to, c.destination)))
        .sum();
    loads.max(unloads)
}

#[derive(Clone, Copy)]
enum Transfer {
    Load(LocationIndex),
    Unload(LocationIndex),
    Swap {
        load: LocationIndex,
        unload: LocationIndex,
    },
}

impl Transfer {
    fn load(self) -> Option<LocationIndex> {
        match self {
            Transfer::Load(destination)
            | Transfer::Swap {
                load: destination, ..
            } => Some(destination),
            Transfer::Unload(_) => None,
        }
    }

    fn unload(self) -> Option<LocationIndex> {
        match self {
            Transfer::Unload(destination)
            | Transfer::Swap {
                unload: destination,
                ..
            } => Some(destination),
            Transfer::Load(_) => None,
        }
    }
}

fn add_dock_cargo(state: &mut WorldState, cargo: DockCargo) -> Result<(), Error> {
    state.add_dock_cargo(cargo).ok_or(Error::DockCargoOverflow {
        location: cargo.location.get(),
        destination: cargo.destination.get(),
    })
}

fn validate_travel_times(travel_times: &[Vec<Tick>]) -> Result<(), Error> {
    let n = travel_times.len();
    if n == 0 {
        return Err(Error::EmptyTravelTimes);
    }
    if travel_times.iter().any(|row| row.len() != n) {
        return Err(Error::NonSquareTravelTimes);
    }
    for (i, row) in travel_times.iter().enumerate() {
        for (j, &Tick(time)) in row.iter().enumerate() {
            if i == j && time != 0 {
                return Err(Error::NonZeroDiagonal { index: i });
            }
            if i != j && time == 0 {
                return Err(Error::NonPositiveTravelTime { from: i, to: j });
            }
        }
    }
    Ok(())
}

fn check_cargo_manifest(
    manifest: Vec<CargoManifestEntry>,
    locations: usize,
) -> Result<Vec<DockCargo>, Error> {
    manifest
        .into_iter()
        .enumerate()
        .map(|(i, entry)| entry.check(i, locations))
        .collect()
}

#[cfg(test)]
mod test {
    use serde_json::{Value, json};

    use super::*;

    fn init(parameters: Value) -> Result<Simulation, Error> {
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

    fn send(sim: &mut Simulation, id: &str, destination: usize) -> Result<WorldState, Error> {
        sim.set_destination(SetDestinationCommand {
            vessel_id: id.to_string(),
            destination: LocationIndex::new(destination),
        })
        .cloned()
    }

    fn vessel(sim: &Simulation, id: &str) -> VesselState {
        sim.state().vessels[id].state
    }

    fn idle(location: usize) -> VesselState {
        VesselState::Idle {
            location: LocationIndex::assume_checked(location),
        }
    }

    fn dock(sim: &mut Simulation, id: &str) -> Result<WorldState, Error> {
        sim.dock(DockCommand {
            vessel_id: id.to_string(),
        })
        .cloned()
    }

    fn undock(sim: &mut Simulation, id: &str) -> Result<WorldState, Error> {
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
            location: LocationIndex::assume_checked(location),
        }
    }

    fn transit(from: usize, to: usize, arrives_at_tick: u64) -> VesselState {
        VesselState::Transit {
            from: LocationIndex::assume_checked(from),
            to: LocationIndex::assume_checked(to),
            arrives_at_tick: Tick(arrives_at_tick),
        }
    }

    fn init_error(parameters: Value) -> Error {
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
            Error::EmptyTravelTimes
        );
    }

    #[test]
    fn init_rejects_non_square_travel_times() {
        assert_eq!(
            init_error(
                json!({"travel_times": [[0, 1], [1]], "dock_throughput": [1, 1], "vessels": []})
            ),
            Error::NonSquareTravelTimes
        );
    }

    #[test]
    fn init_rejects_nonzero_diagonal() {
        assert_eq!(
            init_error(
                json!({"travel_times": [[0, 1], [1, 2]], "dock_throughput": [1, 1], "vessels": []})
            ),
            Error::NonZeroDiagonal { index: 1 }
        );
    }

    #[test]
    fn init_rejects_zero_off_diagonal() {
        assert_eq!(
            init_error(
                json!({"travel_times": [[0, 0], [1, 0]], "dock_throughput": [1, 1], "vessels": []})
            ),
            Error::NonPositiveTravelTime { from: 0, to: 1 }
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
            Error::DuplicateVesselId("v1".to_string())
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
            Error::VesselLocationOutOfRange {
                vessel_id: "v1".to_string(),
                location: 2,
            }
        );
    }

    fn init_with_manifest(manifest: Value) -> Result<Simulation, Error> {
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
            Error::DockThroughputLength { expected: 2 }
        );
    }

    #[test]
    fn init_rejects_zero_dock_throughput() {
        assert_eq!(
            init_error(json!({
                "travel_times": [[0, 1], [1, 0]],
                "dock_throughput": [1, 0],
                "vessels": [],
            })),
            Error::NonPositiveDockThroughput { location: 1 }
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
    fn init_rejects_manifest_overflow() {
        assert_eq!(
            init_with_manifest(json!([
                {"location": 0, "destination": 1, "quantity": u64::MAX},
                {"location": 0, "destination": 1, "quantity": 1},
            ]))
            .err()
            .unwrap(),
            Error::DockCargoOverflow {
                location: 0,
                destination: 1,
            }
        );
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
            Error::ManifestLocationOutOfRange {
                entry: 1,
                location: 2,
            }
        );
    }

    #[test]
    fn init_rejects_manifest_destination_out_of_range() {
        assert_eq!(
            init_with_manifest(json!([{"location": 0, "destination": 2, "quantity": 1}]))
                .err()
                .unwrap(),
            Error::ManifestDestinationOutOfRange {
                entry: 0,
                destination: 2,
            }
        );
    }

    #[test]
    fn init_rejects_manifest_destination_at_location() {
        assert_eq!(
            init_with_manifest(json!([{"location": 1, "destination": 1, "quantity": 1}]))
                .err()
                .unwrap(),
            Error::ManifestDestinationIsLocation { entry: 0 }
        );
    }

    #[test]
    fn init_rejects_manifest_zero_quantity() {
        assert_eq!(
            init_with_manifest(json!([{"location": 0, "destination": 1, "quantity": 0}]))
                .err()
                .unwrap(),
            Error::ManifestZeroQuantity { entry: 0 }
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
        assert_eq!(
            send(&mut sim, "v9", 1).unwrap_err(),
            Error::UnknownVessel("v9".to_string())
        );
    }

    #[test]
    fn set_destination_rejects_vessel_in_transit() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(
            send(&mut sim, "v1", 2).unwrap_err(),
            Error::VesselNotIdle("v1".to_string())
        );
    }

    #[test]
    fn set_destination_rejects_destination_out_of_range() {
        let mut sim = two_vessels();
        assert_eq!(
            send(&mut sim, "v1", 3).unwrap_err(),
            Error::DestinationOutOfRange(3)
        );
    }

    #[test]
    fn set_destination_checks_destination_before_vessel() {
        let mut sim = two_vessels();
        assert_eq!(
            send(&mut sim, "v9", 3).unwrap_err(),
            Error::DestinationOutOfRange(3)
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
            Error::ArrivalOverflow("v1".to_string())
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

    fn tick_with_manifest(sim: &mut Simulation, manifest: Value) -> Result<WorldState, Error> {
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
            Error::ManifestZeroQuantity { entry: 1 }
        );
        assert_eq!(sim.state(), &before);
        assert_eq!(sim.committed.tick, Tick(0));
    }

    #[test]
    fn tick_rejects_manifest_overflow_without_advancing() {
        let mut sim = init_with_manifest(json!([
            {"location": 0, "destination": 1, "quantity": u64::MAX},
        ]))
        .unwrap();
        let before = sim.state().clone();
        assert_eq!(
            tick_with_manifest(
                &mut sim,
                json!([{"location": 0, "destination": 1, "quantity": 1}]),
            )
            .unwrap_err(),
            Error::DockCargoOverflow {
                location: 0,
                destination: 1,
            }
        );
        assert_eq!(sim.state(), &before);
        assert_eq!(sim.committed, before);
    }

    #[test]
    fn tick_rejects_tick_overflow() {
        let mut sim = two_vessels();
        sim.planned.tick = Tick(u64::MAX);
        sim.committed.tick = Tick(u64::MAX);
        assert_eq!(
            sim.tick(TickCommand::default()).unwrap_err(),
            Error::TickOverflow
        );
        assert_eq!(sim.state().tick, Tick(u64::MAX));
    }

    fn state_at(sim: &Simulation, tick: u64) -> Result<WorldState, Error> {
        sim.state_at(GetStateAtCommand { tick: Tick(tick) })
            .cloned()
    }

    #[test]
    fn state_at_0_is_the_init_state() {
        let mut sim = init_with_manifest(json!([
            {"location": 0, "destination": 1, "quantity": 2},
        ]))
        .unwrap();
        let initial = sim.state().clone();
        tick_with_manifest(
            &mut sim,
            json!([{"location": 1, "destination": 0, "quantity": 1}]),
        )
        .unwrap();
        assert_eq!(state_at(&sim, 0).unwrap(), initial);
    }

    #[test]
    fn state_at_returns_each_committed_state() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        let mut committed = vec![sim.committed.clone()];
        for _ in 0..5 {
            committed.push(sim.tick(TickCommand::default()).unwrap().clone());
        }
        for (tick, state) in committed.iter().enumerate() {
            assert_eq!(&state_at(&sim, tick as u64).unwrap(), state);
        }
        assert_eq!(
            state_at(&sim, 3).unwrap().vessels["v1"].state,
            transit(0, 1, 4)
        );
        assert_eq!(state_at(&sim, 4).unwrap().vessels["v1"].state, idle(1));
    }

    #[test]
    fn state_at_current_tick_ignores_planned_commands() {
        let mut sim = two_vessels();
        sim.tick(TickCommand::default()).unwrap();
        let committed = sim.state().clone();
        send(&mut sim, "v1", 1).unwrap();
        assert_eq!(state_at(&sim, 1).unwrap(), committed);
        assert_ne!(sim.state(), &committed);
    }

    #[test]
    fn state_at_rejects_future_tick() {
        let mut sim = two_vessels();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(
            state_at(&sim, 2).unwrap_err(),
            Error::FutureTick {
                tick: 2,
                current: 1,
            }
        );
    }

    #[test]
    fn rejected_tick_is_not_recorded() {
        let mut sim = two_vessels();
        tick_with_manifest(
            &mut sim,
            json!([{"location": 0, "destination": 0, "quantity": 1}]),
        )
        .unwrap_err();
        assert_eq!(
            state_at(&sim, 1).unwrap_err(),
            Error::FutureTick {
                tick: 1,
                current: 0,
            }
        );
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
        assert_eq!(
            dock(&mut sim, "v9").unwrap_err(),
            Error::UnknownVessel("v9".to_string())
        );
    }

    #[test]
    fn dock_rejects_vessel_in_transit() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(
            dock(&mut sim, "v1").unwrap_err(),
            Error::VesselNotIdle("v1".to_string())
        );
    }

    #[test]
    fn set_destination_rejects_docked_vessel() {
        let mut sim = two_vessels();
        dock(&mut sim, "v1").unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(
            send(&mut sim, "v1", 2).unwrap_err(),
            Error::VesselNotIdle("v1".to_string())
        );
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
        assert_eq!(
            undock(&mut sim, "v9").unwrap_err(),
            Error::UnknownVessel("v9".to_string())
        );
    }

    #[test]
    fn undock_rejects_committed_transit() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        sim.tick(TickCommand::default()).unwrap();
        assert_eq!(
            undock(&mut sim, "v1").unwrap_err(),
            Error::VesselNotDocked("v1".to_string())
        );
    }

    #[test]
    fn undock_rejects_planned_transit() {
        let mut sim = two_vessels();
        send(&mut sim, "v1", 1).unwrap();
        let before = sim.state().clone();
        assert_eq!(
            undock(&mut sim, "v1").unwrap_err(),
            Error::VesselNotDocked("v1".to_string())
        );
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn set_destination_rejects_vessel_undocking_this_tick() {
        let mut sim = docked_sim("v1");
        undock(&mut sim, "v1").unwrap();
        assert_eq!(
            send(&mut sim, "v1", 2).unwrap_err(),
            Error::VesselNotIdle("v1".to_string())
        );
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

    fn next_tick(sim: &mut Simulation) {
        sim.tick(TickCommand::default()).unwrap();
    }

    fn load(sim: &mut Simulation, id: &str, destination: usize) -> Result<WorldState, Error> {
        sim.load(LoadCommand {
            vessel_id: id.to_string(),
            destination: LocationIndex::new(destination),
        })
        .cloned()
    }

    fn unload(sim: &mut Simulation, id: &str, destination: usize) -> Result<WorldState, Error> {
        sim.unload(UnloadCommand {
            vessel_id: id.to_string(),
            destination: LocationIndex::new(destination),
        })
        .cloned()
    }

    fn swap(
        sim: &mut Simulation,
        id: &str,
        load_destination: usize,
        unload_destination: usize,
    ) -> Result<WorldState, Error> {
        sim.swap(SwapCommand {
            vessel_id: id.to_string(),
            load_destination: LocationIndex::new(load_destination),
            unload_destination: LocationIndex::new(unload_destination),
        })
        .cloned()
    }

    fn dock_cargo(sim: &Simulation) -> Value {
        serde_json::to_value(&sim.state().cargo).unwrap()
    }

    fn vessel_cargo(sim: &Simulation, id: &str) -> Value {
        serde_json::to_value(&sim.state().vessels[id].cargo).unwrap()
    }

    /// v1 and v2 committed docked at location 0, which has throughput 2 and 3 units of cargo.
    fn cargo_sim() -> Simulation {
        let mut sim = init(json!({
            "travel_times": [[0, 4, 7], [4, 0, 3], [7, 3, 0]],
            "dock_throughput": [2, 1, 1],
            "vessels": [{"id": "v1", "location": 0}, {"id": "v2", "location": 0}],
            "cargo_manifest": [
                {"location": 0, "destination": 2, "quantity": 2},
                {"location": 0, "destination": 1, "quantity": 1},
            ],
        }))
        .unwrap();
        dock(&mut sim, "v1").unwrap();
        dock(&mut sim, "v2").unwrap();
        next_tick(&mut sim);
        sim
    }

    #[test]
    fn load_moves_cargo_from_dock_to_vessel() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 2).unwrap();
        assert_eq!(
            dock_cargo(&sim),
            json!([
                {"location": 0, "destination": 2, "quantity": 1},
                {"location": 0, "destination": 1, "quantity": 1},
            ])
        );
        assert_eq!(
            vessel_cargo(&sim, "v1"),
            json!([{"destination": 2, "quantity": 1}])
        );
        assert_eq!(sim.committed.cargo[0].quantity, 2);
    }

    #[test]
    fn load_rejects_unknown_vessel() {
        let mut sim = cargo_sim();
        assert_eq!(
            load(&mut sim, "v9", 2).unwrap_err(),
            Error::UnknownVessel("v9".to_string())
        );
    }

    #[test]
    fn load_rejects_vessel_docking_this_tick() {
        let mut sim = two_vessels();
        dock(&mut sim, "v1").unwrap();
        assert_eq!(
            load(&mut sim, "v1", 2).unwrap_err(),
            Error::VesselNotDocked("v1".to_string())
        );
    }

    #[test]
    fn load_rejects_vessel_undocking_this_tick() {
        let mut sim = cargo_sim();
        undock(&mut sim, "v1").unwrap();
        assert_eq!(
            load(&mut sim, "v1", 2).unwrap_err(),
            Error::VesselNotDocked("v1".to_string())
        );
    }

    #[test]
    fn load_rejects_destination_out_of_range() {
        let mut sim = cargo_sim();
        assert_eq!(
            load(&mut sim, "v1", 3).unwrap_err(),
            Error::DestinationOutOfRange(3)
        );
    }

    #[test]
    fn transfer_checks_destination_before_vessel() {
        let mut sim = two_vessels();
        assert_eq!(
            load(&mut sim, "v9", 3).unwrap_err(),
            Error::DestinationOutOfRange(3)
        );
    }

    #[test]
    fn load_rejects_missing_dock_cargo() {
        let mut sim = cargo_sim();
        assert_eq!(
            load(&mut sim, "v1", 0).unwrap_err(),
            Error::NoDockCargo {
                location: 0,
                destination: 0,
            }
        );
    }

    #[test]
    fn load_rejects_over_throughput_without_effect() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 2).unwrap();
        load(&mut sim, "v1", 2).unwrap();
        let before = sim.state().clone();
        assert_eq!(
            load(&mut sim, "v1", 1).unwrap_err(),
            Error::ThroughputExceeded {
                operations: 3,
                throughput: 2,
                location: 0,
            }
        );
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn throughput_is_shared_across_vessels() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 2).unwrap();
        load(&mut sim, "v2", 2).unwrap();
        assert_eq!(
            load(&mut sim, "v1", 1).unwrap_err(),
            Error::ThroughputExceeded {
                operations: 3,
                throughput: 2,
                location: 0,
            }
        );
    }

    #[test]
    fn throughput_resets_on_tick() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 2).unwrap();
        load(&mut sim, "v1", 2).unwrap();
        next_tick(&mut sim);
        load(&mut sim, "v1", 1).unwrap();
    }

    #[test]
    fn rejected_transfer_uses_no_throughput() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 0).unwrap_err();
        unload(&mut sim, "v1", 2).unwrap_err();
        load(&mut sim, "v1", 2).unwrap();
        load(&mut sim, "v1", 2).unwrap();
    }

    #[test]
    fn unload_of_loaded_cargo_cancels_the_load() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 2).unwrap();
        unload(&mut sim, "v1", 2).unwrap();
        assert_eq!(vessel_cargo(&sim, "v1"), json!([]));
        assert_eq!(
            dock_cargo(&sim),
            json!([
                {"location": 0, "destination": 2, "quantity": 2},
                {"location": 0, "destination": 1, "quantity": 1},
            ])
        );
        load(&mut sim, "v1", 2).unwrap();
        load(&mut sim, "v1", 1).unwrap();
        assert_eq!(
            load(&mut sim, "v1", 2).unwrap_err(),
            Error::ThroughputExceeded {
                operations: 3,
                throughput: 2,
                location: 0,
            }
        );
    }

    #[test]
    fn unload_at_destination_delivers_cargo() {
        let mut sim = init(json!({
            "travel_times": [[0, 1], [1, 0]],
            "dock_throughput": [1, 1],
            "vessels": [{"id": "v1", "location": 0}],
            "cargo_manifest": [{"location": 0, "destination": 1, "quantity": 1}],
        }))
        .unwrap();
        dock(&mut sim, "v1").unwrap();
        next_tick(&mut sim);
        load(&mut sim, "v1", 1).unwrap();
        undock(&mut sim, "v1").unwrap();
        next_tick(&mut sim);
        send(&mut sim, "v1", 1).unwrap();
        next_tick(&mut sim);
        dock(&mut sim, "v1").unwrap();
        next_tick(&mut sim);
        unload(&mut sim, "v1", 1).unwrap();
        assert_eq!(vessel_cargo(&sim, "v1"), json!([]));
        assert_eq!(dock_cargo(&sim), json!([]));
    }

    #[test]
    fn unload_rejects_dock_cargo_overflow_without_effect() {
        let mut sim = init(json!({
            "travel_times": [[0, 1], [1, 0]],
            "dock_throughput": [1, 1],
            "vessels": [{"id": "v1", "location": 0}],
            "cargo_manifest": [{"location": 0, "destination": 1, "quantity": u64::MAX}],
        }))
        .unwrap();
        dock(&mut sim, "v1").unwrap();
        next_tick(&mut sim);
        load(&mut sim, "v1", 1).unwrap();
        tick_with_manifest(
            &mut sim,
            json!([{"location": 0, "destination": 1, "quantity": 1}]),
        )
        .unwrap();
        let before = sim.state().clone();
        assert_eq!(
            unload(&mut sim, "v1", 1).unwrap_err(),
            Error::DockCargoOverflow {
                location: 0,
                destination: 1,
            }
        );
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn load_rejects_vessel_cargo_overflow_without_effect() {
        let mut sim = cargo_sim();
        for state in [&mut sim.planned, &mut sim.committed] {
            state.vessels.get_mut("v1").unwrap().cargo = vec![crate::world_state::Cargo {
                destination: LocationIndex::assume_checked(2),
                quantity: u64::MAX,
            }];
        }
        let before = sim.state().clone();
        assert_eq!(
            load(&mut sim, "v1", 2).unwrap_err(),
            Error::VesselCargoOverflow {
                vessel_id: "v1".to_string(),
                destination: 2,
            }
        );
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn unload_rejects_missing_vessel_cargo() {
        let mut sim = cargo_sim();
        assert_eq!(
            unload(&mut sim, "v1", 2).unwrap_err(),
            Error::NoVesselCargo {
                vessel_id: "v1".to_string(),
                destination: 2,
            }
        );
    }

    #[test]
    fn unload_rejects_vessel_not_docked() {
        let mut sim = two_vessels();
        assert_eq!(
            unload(&mut sim, "v1", 2).unwrap_err(),
            Error::VesselNotDocked("v1".to_string())
        );
    }

    #[test]
    fn undock_after_load_keeps_cargo() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 2).unwrap();
        undock(&mut sim, "v1").unwrap();
        next_tick(&mut sim);
        assert_eq!(sim.committed.vessels["v1"].state, idle(0));
        assert_eq!(
            vessel_cargo(&sim, "v1"),
            json!([{"destination": 2, "quantity": 1}])
        );
    }

    #[test]
    fn swap_exchanges_cargo_as_one_operation() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 2).unwrap();
        next_tick(&mut sim);
        swap(&mut sim, "v1", 1, 2).unwrap();
        assert_eq!(
            vessel_cargo(&sim, "v1"),
            json!([{"destination": 1, "quantity": 1}])
        );
        assert_eq!(
            dock_cargo(&sim),
            json!([{"location": 0, "destination": 2, "quantity": 2}])
        );
        load(&mut sim, "v2", 2).unwrap();
        assert_eq!(
            load(&mut sim, "v2", 2).unwrap_err(),
            Error::ThroughputExceeded {
                operations: 3,
                throughput: 2,
                location: 0,
            }
        );
    }

    #[test]
    fn separate_load_and_unload_count_as_one_swap() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 2).unwrap();
        next_tick(&mut sim);
        load(&mut sim, "v1", 1).unwrap();
        unload(&mut sim, "v1", 2).unwrap();
        load(&mut sim, "v2", 2).unwrap();
        assert_eq!(
            load(&mut sim, "v2", 2).unwrap_err(),
            Error::ThroughputExceeded {
                operations: 3,
                throughput: 2,
                location: 0,
            }
        );
    }

    #[test]
    fn undocking_vessel_transfers_still_count() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 2).unwrap();
        undock(&mut sim, "v1").unwrap();
        load(&mut sim, "v2", 2).unwrap();
        assert_eq!(
            load(&mut sim, "v2", 1).unwrap_err(),
            Error::ThroughputExceeded {
                operations: 3,
                throughput: 2,
                location: 0,
            }
        );
    }

    #[test]
    fn swap_cannot_load_what_it_unloads() {
        let mut sim = cargo_sim();
        load(&mut sim, "v1", 1).unwrap();
        next_tick(&mut sim);
        let before = sim.state().clone();
        assert_eq!(
            swap(&mut sim, "v1", 1, 1).unwrap_err(),
            Error::NoDockCargo {
                location: 0,
                destination: 1,
            }
        );
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn swap_cannot_unload_what_it_loads() {
        let mut sim = cargo_sim();
        let before = sim.state().clone();
        assert_eq!(
            swap(&mut sim, "v1", 2, 2).unwrap_err(),
            Error::NoVesselCargo {
                vessel_id: "v1".to_string(),
                destination: 2,
            }
        );
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn swap_checks_load_destination_range_first() {
        let mut sim = cargo_sim();
        assert_eq!(
            swap(&mut sim, "v1", 5, 4).unwrap_err(),
            Error::DestinationOutOfRange(5)
        );
    }
}
