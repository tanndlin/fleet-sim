use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidCommand(String),
    NotInitialized,
    AlreadyInitialized,
    EmptyTravelTimes,
    NonSquareTravelTimes,
    NonZeroDiagonal {
        index: usize,
    },
    NonPositiveTravelTime {
        from: usize,
        to: usize,
    },
    DockThroughputLength {
        expected: usize,
    },
    NonPositiveDockThroughput {
        location: usize,
    },
    VesselLocationOutOfRange {
        vessel_id: String,
        location: usize,
    },
    DuplicateVesselId(String),
    ManifestLocationOutOfRange {
        entry: usize,
        location: usize,
    },
    ManifestDestinationOutOfRange {
        entry: usize,
        destination: usize,
    },
    ManifestDestinationIsLocation {
        entry: usize,
    },
    ManifestZeroQuantity {
        entry: usize,
    },
    UnknownVessel(String),
    VesselNotIdle(String),
    VesselNotDocked(String),
    DestinationOutOfRange(usize),
    ArrivalOverflow(String),
    TickOverflow,
    FutureTick {
        tick: u64,
        current: u64,
    },
    DockCargoOverflow {
        location: usize,
        destination: usize,
    },
    VesselCargoOverflow {
        vessel_id: String,
        destination: usize,
    },
    NoDockCargo {
        location: usize,
        destination: usize,
    },
    NoVesselCargo {
        vessel_id: String,
        destination: usize,
    },
    ThroughputExceeded {
        operations: u64,
        throughput: u32,
        location: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidCommand(reason) => write!(f, "invalid command: {reason}"),
            Error::NotInitialized => write!(f, "simulation not initialized"),
            Error::AlreadyInitialized => write!(f, "simulation already initialized"),
            Error::EmptyTravelTimes => write!(f, "travel_times must not be empty"),
            Error::NonSquareTravelTimes => write!(f, "travel_times must be an NxN matrix"),
            Error::NonZeroDiagonal { index } => {
                write!(f, "travel_times[{index}][{index}] must be 0")
            }
            Error::NonPositiveTravelTime { from, to } => {
                write!(f, "travel_times[{from}][{to}] must be positive")
            }
            Error::DockThroughputLength { expected } => {
                write!(f, "dock_throughput must have {expected} entries")
            }
            Error::NonPositiveDockThroughput { location } => {
                write!(f, "dock_throughput[{location}] must be positive")
            }
            Error::VesselLocationOutOfRange {
                vessel_id,
                location,
            } => write!(f, "vessel {vessel_id} location {location} is out of range"),
            Error::DuplicateVesselId(id) => write!(f, "duplicate vessel id {id}"),
            Error::ManifestLocationOutOfRange { entry, location } => write!(
                f,
                "cargo_manifest[{entry}] location {location} is out of range"
            ),
            Error::ManifestDestinationOutOfRange { entry, destination } => write!(
                f,
                "cargo_manifest[{entry}] destination {destination} is out of range"
            ),
            Error::ManifestDestinationIsLocation { entry } => write!(
                f,
                "cargo_manifest[{entry}] destination must differ from location"
            ),
            Error::ManifestZeroQuantity { entry } => {
                write!(f, "cargo_manifest[{entry}] quantity must be positive")
            }
            Error::UnknownVessel(id) => write!(f, "unknown vessel {id}"),
            Error::VesselNotIdle(id) => write!(f, "vessel {id} is not idle"),
            Error::VesselNotDocked(id) => write!(f, "vessel {id} is not docked"),
            Error::DestinationOutOfRange(destination) => {
                write!(f, "destination {destination} is out of range")
            }
            Error::ArrivalOverflow(id) => write!(f, "arrival tick for vessel {id} overflows"),
            Error::TickOverflow => write!(f, "tick overflows"),
            Error::FutureTick { tick, current } => {
                write!(f, "tick {tick} is in the future (current tick: {current})")
            }
            Error::DockCargoOverflow {
                location,
                destination,
            } => write!(
                f,
                "cargo for destination {destination} at location {location} overflows"
            ),
            Error::VesselCargoOverflow {
                vessel_id,
                destination,
            } => write!(
                f,
                "vessel {vessel_id} cargo for destination {destination} overflows"
            ),
            Error::NoDockCargo {
                location,
                destination,
            } => write!(
                f,
                "no cargo for destination {destination} at location {location}"
            ),
            Error::NoVesselCargo {
                vessel_id,
                destination,
            } => write!(
                f,
                "vessel {vessel_id} has no cargo for destination {destination}"
            ),
            Error::ThroughputExceeded {
                operations,
                throughput,
                location,
            } => write!(
                f,
                "transfer of {operations} operations exceeds dock throughput of {throughput} at location {location}"
            ),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn assert_messages(cases: &[(Error, &str)]) {
        for (error, message) in cases {
            assert_eq!(&error.to_string(), message);
        }
    }

    fn id(id: &str) -> String {
        id.to_string()
    }

    #[test]
    fn protocol_messages() {
        assert_messages(&[
            (Error::InvalidCommand(id("bad")), "invalid command: bad"),
            (Error::NotInitialized, "simulation not initialized"),
            (Error::AlreadyInitialized, "simulation already initialized"),
            (
                Error::FutureTick {
                    tick: 99,
                    current: 13,
                },
                "tick 99 is in the future (current tick: 13)",
            ),
        ]);
    }

    #[test]
    fn init_messages() {
        assert_messages(&[
            (Error::EmptyTravelTimes, "travel_times must not be empty"),
            (
                Error::NonSquareTravelTimes,
                "travel_times must be an NxN matrix",
            ),
            (
                Error::NonZeroDiagonal { index: 1 },
                "travel_times[1][1] must be 0",
            ),
            (
                Error::NonPositiveTravelTime { from: 0, to: 1 },
                "travel_times[0][1] must be positive",
            ),
            (
                Error::DockThroughputLength { expected: 2 },
                "dock_throughput must have 2 entries",
            ),
            (
                Error::NonPositiveDockThroughput { location: 1 },
                "dock_throughput[1] must be positive",
            ),
            (
                Error::VesselLocationOutOfRange {
                    vessel_id: id("v1"),
                    location: 2,
                },
                "vessel v1 location 2 is out of range",
            ),
            (Error::DuplicateVesselId(id("v1")), "duplicate vessel id v1"),
        ]);
    }

    #[test]
    fn manifest_messages() {
        assert_messages(&[
            (
                Error::ManifestLocationOutOfRange {
                    entry: 1,
                    location: 2,
                },
                "cargo_manifest[1] location 2 is out of range",
            ),
            (
                Error::ManifestDestinationOutOfRange {
                    entry: 0,
                    destination: 2,
                },
                "cargo_manifest[0] destination 2 is out of range",
            ),
            (
                Error::ManifestDestinationIsLocation { entry: 0 },
                "cargo_manifest[0] destination must differ from location",
            ),
            (
                Error::ManifestZeroQuantity { entry: 0 },
                "cargo_manifest[0] quantity must be positive",
            ),
        ]);
    }

    #[test]
    fn vessel_messages() {
        assert_messages(&[
            (Error::UnknownVessel(id("v9")), "unknown vessel v9"),
            (Error::VesselNotIdle(id("v1")), "vessel v1 is not idle"),
            (Error::VesselNotDocked(id("v1")), "vessel v1 is not docked"),
            (
                Error::DestinationOutOfRange(3),
                "destination 3 is out of range",
            ),
            (
                Error::ArrivalOverflow(id("v1")),
                "arrival tick for vessel v1 overflows",
            ),
        ]);
    }

    #[test]
    fn overflow_messages() {
        assert_messages(&[
            (Error::TickOverflow, "tick overflows"),
            (
                Error::DockCargoOverflow {
                    location: 0,
                    destination: 1,
                },
                "cargo for destination 1 at location 0 overflows",
            ),
            (
                Error::VesselCargoOverflow {
                    vessel_id: id("v1"),
                    destination: 2,
                },
                "vessel v1 cargo for destination 2 overflows",
            ),
        ]);
    }

    #[test]
    fn transfer_messages() {
        assert_messages(&[
            (
                Error::NoDockCargo {
                    location: 0,
                    destination: 1,
                },
                "no cargo for destination 1 at location 0",
            ),
            (
                Error::NoVesselCargo {
                    vessel_id: id("v1"),
                    destination: 2,
                },
                "vessel v1 has no cargo for destination 2",
            ),
            (
                Error::ThroughputExceeded {
                    operations: 3,
                    throughput: 2,
                    location: 0,
                },
                "transfer of 3 operations exceeds dock throughput of 2 at location 0",
            ),
        ]);
    }
}
