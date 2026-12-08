use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

#[derive(Clone, Copy)]
struct Step {
    note: &'static str,
    command: &'static str,
    response: &'static str,
}

const EXAMPLE_STEPS: &[Step] = &[
    Step {
        note: "init with 3 locations and 2 vessels",
        command: r#"{"command":"init","parameters":{"travel_times":[[0,4,7],[4,0,3],[7,3,0]],"dock_throughput":[1,1,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":2}]}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "send v1 to location 2",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"transit","from":0,"to":2,"arrives_at_tick":7,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "override v1 to location 1 (still valid before tick)",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"transit","from":0,"to":1,"arrives_at_tick":4,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 1 commits destination 1",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":1,"vessels":{"v1":{"state":"transit","from":0,"to":1,"arrives_at_tick":4,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "rejected: v1 is committed to transit since last tick",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
        response: r#"{"status":"error","payload":{"message":"vessel v1 is not idle"}}"#,
    },
    Step {
        note: "tick 2: v1 still in transit",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":2,"vessels":{"v1":{"state":"transit","from":0,"to":1,"arrives_at_tick":4,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 3: v1 still in transit",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":3,"vessels":{"v1":{"state":"transit","from":0,"to":1,"arrives_at_tick":4,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 4: v1 arrives at location 1 and reports idle",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":4,"vessels":{"v1":{"state":"idle","location":1,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "v1 arrived, so it can be commanded on the same tick",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
        response: r#"{"status":"ok","payload":{"tick":4,"vessels":{"v1":{"state":"transit","from":1,"to":2,"arrives_at_tick":7,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
];

const NOT_IDLE_NAMES_VESSEL_STEPS: &[Step] = &[
    Step {
        note: "init with 2 locations and 2 vessels",
        command: r#"{"command":"init","parameters":{"travel_times":[[0,2],[2,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":1}]}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]},"v2":{"state":"idle","location":1,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "send v2 to location 0",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v2","destination":0}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]},"v2":{"state":"transit","from":1,"to":0,"arrives_at_tick":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 1 commits v2 to transit",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":1,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]},"v2":{"state":"transit","from":1,"to":0,"arrives_at_tick":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "rejected: error names v2",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v2","destination":1}}"#,
        response: r#"{"status":"error","payload":{"message":"vessel v2 is not idle"}}"#,
    },
];

const SET_DESTINATION_TO_CURRENT_LOCATION_STEPS: &[Step] = &[
    Step {
        note: "init with 2 locations and 1 vessel",
        command: r#"{"command":"init","parameters":{"travel_times":[[0,2],[2,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0}]}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "no-op: v1 is already at location 0",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":0}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "send v1 to location 1",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"transit","from":0,"to":1,"arrives_at_tick":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "sending v1 back to location 0 cancels the planned trip",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":0}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]}},"cargo":[]}}"#,
    },
];

const INIT_FIRST_AND_ONCE_STEPS: &[Step] = &[
    Step {
        note: "rejected: tick before init",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"error","payload":{"message":"simulation not initialized"}}"#,
    },
    Step {
        note: "init",
        command: r#"{"command":"init","parameters":{"travel_times":[[0,2],[2,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0}]}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "rejected: second init",
        command: r#"{"command":"init","parameters":{"travel_times":[[0,2],[2,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":1}]}}"#,
        response: r#"{"status":"error","payload":{"message":"simulation already initialized"}}"#,
    },
    Step {
        note: "state is unchanged by the rejected init",
        command: r#"{"command":"get_state","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]}},"cargo":[]}}"#,
    },
];

const FAILED_INIT_CAN_BE_RETRIED_STEPS: &[Step] = &[
    Step {
        note: "rejected: invalid travel_times",
        command: r#"{"command":"init","parameters":{"travel_times":[[0,2],[2,5]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0}]}}"#,
        response: r#"{"status":"error","payload":{"message":"travel_times[1][1] must be 0"}}"#,
    },
    Step {
        note: "corrected init succeeds",
        command: r#"{"command":"init","parameters":{"travel_times":[[0,2],[2,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0}]}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]}},"cargo":[]}}"#,
    },
];

const CARGO_EXAMPLE_STEPS: &[Step] = &[
    Step {
        note: "init with 3 locations, dock throughput and 2 vessels",
        command: r#"{"command":"init","parameters":{"travel_times":[[0,4,7],[4,0,3],[7,3,0]],"dock_throughput":[2,4,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":2}]}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 1: 1 unit to dest 2 and 1 unit to dest 1 arrive at location 0",
        command: r#"{"command":"tick","parameters":{"cargo_manifest":[{"location":0,"destination":2,"quantity":1},{"location":0,"destination":1,"quantity":1}]}}"#,
        response: r#"{"status":"ok","payload":{"tick":1,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[{"location":0,"destination":2,"quantity":1},{"location":0,"destination":1,"quantity":1}]}}"#,
    },
    Step {
        note: "dock v1 at location 0",
        command: r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        response: r#"{"status":"ok","payload":{"tick":1,"vessels":{"v1":{"state":"docked","location":0,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[{"location":0,"destination":2,"quantity":1},{"location":0,"destination":1,"quantity":1}]}}"#,
    },
    Step {
        note: "tick 2 commits the dock",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":2,"vessels":{"v1":{"state":"docked","location":0,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[{"location":0,"destination":2,"quantity":1},{"location":0,"destination":1,"quantity":1}]}}"#,
    },
    Step {
        note: "load dest 2",
        command: r#"{"command":"load","parameters":{"vessel_id":"v1","destination":2}}"#,
        response: r#"{"status":"ok","payload":{"tick":2,"vessels":{"v1":{"state":"docked","location":0,"cargo":[{"destination":2,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[{"location":0,"destination":1,"quantity":1}]}}"#,
    },
    Step {
        note: "load dest 1, using the second of 2 operations",
        command: r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        response: r#"{"status":"ok","payload":{"tick":2,"vessels":{"v1":{"state":"docked","location":0,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 3 commits the loads",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":3,"vessels":{"v1":{"state":"docked","location":0,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "undock v1",
        command: r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        response: r#"{"status":"ok","payload":{"tick":3,"vessels":{"v1":{"state":"idle","location":0,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 4 commits the undock",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":4,"vessels":{"v1":{"state":"idle","location":0,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "send v1 to location 2, arriving at tick 11",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
        response: r#"{"status":"ok","payload":{"tick":4,"vessels":{"v1":{"state":"transit","from":0,"to":2,"arrives_at_tick":11,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 5: v1 in transit",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":5,"vessels":{"v1":{"state":"transit","from":0,"to":2,"arrives_at_tick":11,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 6: v1 in transit",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":6,"vessels":{"v1":{"state":"transit","from":0,"to":2,"arrives_at_tick":11,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 7: v1 in transit",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":7,"vessels":{"v1":{"state":"transit","from":0,"to":2,"arrives_at_tick":11,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 8: v1 in transit",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":8,"vessels":{"v1":{"state":"transit","from":0,"to":2,"arrives_at_tick":11,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 9: v1 in transit",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":9,"vessels":{"v1":{"state":"transit","from":0,"to":2,"arrives_at_tick":11,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 10: v1 in transit",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":10,"vessels":{"v1":{"state":"transit","from":0,"to":2,"arrives_at_tick":11,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 11: v1 arrives at location 2",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":11,"vessels":{"v1":{"state":"idle","location":2,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "dock v1 at location 2",
        command: r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        response: r#"{"status":"ok","payload":{"tick":11,"vessels":{"v1":{"state":"docked","location":2,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 12 commits the dock",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":12,"vessels":{"v1":{"state":"docked","location":2,"cargo":[{"destination":2,"quantity":1},{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "unload dest 2 at location 2 delivers it",
        command: r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":2}}"#,
        response: r#"{"status":"ok","payload":{"tick":12,"vessels":{"v1":{"state":"docked","location":2,"cargo":[{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "tick 13 commits the unload",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":13,"vessels":{"v1":{"state":"docked","location":2,"cargo":[{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
];

/// Continues `CARGO_EXAMPLE_STEPS` after tick 13.
const HISTORY_EXAMPLE_STEPS: &[Step] = &[
    Step {
        note: "query state at a past tick",
        command: r#"{"command":"get_state_at","parameters":{"tick":1}}"#,
        response: r#"{"status":"ok","payload":{"tick":1,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[{"location":0,"destination":2,"quantity":1},{"location":0,"destination":1,"quantity":1}]}}"#,
    },
    Step {
        note: "query current tick, identical to get_state at tick boundary",
        command: r#"{"command":"get_state_at","parameters":{"tick":13}}"#,
        response: r#"{"status":"ok","payload":{"tick":13,"vessels":{"v1":{"state":"docked","location":2,"cargo":[{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "querying the future is an error",
        command: r#"{"command":"get_state_at","parameters":{"tick":99}}"#,
        response: r#"{"status":"error","payload":{"message":"tick 99 is in the future (current tick: 13)"}}"#,
    },
    Step {
        note: "simulation state is unchanged after historical queries",
        command: r#"{"command":"get_state","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":13,"vessels":{"v1":{"state":"docked","location":2,"cargo":[{"destination":1,"quantity":1}]},"v2":{"state":"idle","location":2,"cargo":[]}},"cargo":[]}}"#,
    },
];

const HISTORY_IGNORES_PLANNED_STEPS: &[Step] = &[
    Step {
        note: "init with 2 locations and 1 vessel",
        command: r#"{"command":"init","parameters":{"travel_times":[[0,2],[2,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0}]}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "send v1 to location 1",
        command: r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"transit","from":0,"to":1,"arrives_at_tick":2,"cargo":[]}},"cargo":[]}}"#,
    },
    Step {
        note: "the current tick's committed state does not include the planned trip",
        command: r#"{"command":"get_state_at","parameters":{"tick":0}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]}},"cargo":[]}}"#,
    },
];

const DOCK_THROUGHPUT_STEPS: &[Step] = &[
    Step {
        note: "init with 3 units at location 0, throughput 1",
        command: r#"{"command":"init","parameters":{"travel_times":[[0,2],[2,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":0}],"cargo_manifest":[{"location":0,"destination":1,"quantity":3}]}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"idle","location":0,"cargo":[]},"v2":{"state":"idle","location":0,"cargo":[]}},"cargo":[{"location":0,"destination":1,"quantity":3}]}}"#,
    },
    Step {
        note: "dock v1",
        command: r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"docked","location":0,"cargo":[]},"v2":{"state":"idle","location":0,"cargo":[]}},"cargo":[{"location":0,"destination":1,"quantity":3}]}}"#,
    },
    Step {
        note: "dock v2",
        command: r#"{"command":"dock","parameters":{"vessel_id":"v2"}}"#,
        response: r#"{"status":"ok","payload":{"tick":0,"vessels":{"v1":{"state":"docked","location":0,"cargo":[]},"v2":{"state":"docked","location":0,"cargo":[]}},"cargo":[{"location":0,"destination":1,"quantity":3}]}}"#,
    },
    Step {
        note: "tick 1 commits both docks",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":1,"vessels":{"v1":{"state":"docked","location":0,"cargo":[]},"v2":{"state":"docked","location":0,"cargo":[]}},"cargo":[{"location":0,"destination":1,"quantity":3}]}}"#,
    },
    Step {
        note: "v1 loads, using the dock's only operation",
        command: r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        response: r#"{"status":"ok","payload":{"tick":1,"vessels":{"v1":{"state":"docked","location":0,"cargo":[{"destination":1,"quantity":1}]},"v2":{"state":"docked","location":0,"cargo":[]}},"cargo":[{"location":0,"destination":1,"quantity":2}]}}"#,
    },
    Step {
        note: "rejected: v2 shares the dock's throughput",
        command: r#"{"command":"load","parameters":{"vessel_id":"v2","destination":1}}"#,
        response: r#"{"status":"error","payload":{"message":"transfer of 2 operations exceeds dock throughput of 1 at location 0"}}"#,
    },
    Step {
        note: "tick 2 resets throughput",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":2,"vessels":{"v1":{"state":"docked","location":0,"cargo":[{"destination":1,"quantity":1}]},"v2":{"state":"docked","location":0,"cargo":[]}},"cargo":[{"location":0,"destination":1,"quantity":2}]}}"#,
    },
    Step {
        note: "v2 loads",
        command: r#"{"command":"load","parameters":{"vessel_id":"v2","destination":1}}"#,
        response: r#"{"status":"ok","payload":{"tick":2,"vessels":{"v1":{"state":"docked","location":0,"cargo":[{"destination":1,"quantity":1}]},"v2":{"state":"docked","location":0,"cargo":[{"destination":1,"quantity":1}]}},"cargo":[{"location":0,"destination":1,"quantity":1}]}}"#,
    },
    Step {
        note: "undock v1, keeping its cargo",
        command: r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        response: r#"{"status":"ok","payload":{"tick":2,"vessels":{"v1":{"state":"idle","location":0,"cargo":[{"destination":1,"quantity":1}]},"v2":{"state":"docked","location":0,"cargo":[{"destination":1,"quantity":1}]}},"cargo":[{"location":0,"destination":1,"quantity":1}]}}"#,
    },
    Step {
        note: "rejected: v1 is undocking",
        command: r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":1}}"#,
        response: r#"{"status":"error","payload":{"message":"vessel v1 is not docked"}}"#,
    },
    Step {
        note: "tick 3 commits the undock",
        command: r#"{"command":"tick","parameters":{}}"#,
        response: r#"{"status":"ok","payload":{"tick":3,"vessels":{"v1":{"state":"idle","location":0,"cargo":[{"destination":1,"quantity":1}]},"v2":{"state":"docked","location":0,"cargo":[{"destination":1,"quantity":1}]}},"cargo":[{"location":0,"destination":1,"quantity":1}]}}"#,
    },
];

#[test]
fn example_scenario() {
    run_scenario(EXAMPLE_STEPS);
}

#[test]
fn cargo_example_scenario() {
    run_scenario(CARGO_EXAMPLE_STEPS);
}

#[test]
fn history_example_scenario() {
    run_scenario(&[CARGO_EXAMPLE_STEPS, HISTORY_EXAMPLE_STEPS].concat());
}

#[test]
fn history_ignores_planned_commands() {
    run_scenario(HISTORY_IGNORES_PLANNED_STEPS);
}

#[test]
fn dock_throughput_is_shared_and_resets() {
    run_scenario(DOCK_THROUGHPUT_STEPS);
}

#[test]
fn not_idle_error_names_vessel() {
    run_scenario(NOT_IDLE_NAMES_VESSEL_STEPS);
}

#[test]
fn set_destination_to_current_location() {
    run_scenario(SET_DESTINATION_TO_CURRENT_LOCATION_STEPS);
}

#[test]
fn init_must_come_first_and_only_once() {
    run_scenario(INIT_FIRST_AND_ONCE_STEPS);
}

#[test]
fn failed_init_can_be_retried() {
    run_scenario(FAILED_INIT_CAN_BE_RETRIED_STEPS);
}

fn run_scenario(steps: &[Step]) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_fleet-sim"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to start fleet-sim");

    {
        let mut stdin = child.stdin.take().unwrap();
        for step in steps {
            writeln!(stdin, "{}", step.command).unwrap();
        }
        // stdin is dropped here, closing it so the process exits.
    }

    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut lines = stdout.lines();

    for (i, step) in steps.iter().enumerate() {
        let Some(line) = lines.next() else {
            panic!(
                "step {i} ({}): no response, process exited with {}\nstderr:\n{stderr}",
                step.note, output.status
            );
        };

        // Compare as JSON values so key order (e.g. in `vessels`) doesn't matter.
        let actual: Value = serde_json::from_str(line)
            .unwrap_or_else(|e| panic!("step {i} ({}): invalid JSON {line:?}: {e}", step.note));
        let expected: Value = serde_json::from_str(step.response).unwrap();

        assert_eq!(
            actual, expected,
            "step {i} ({})\ncommand: {}",
            step.note, step.command
        );
    }

    assert_eq!(lines.next(), None, "unexpected extra output");
    assert!(
        output.status.success(),
        "process exited with {}",
        output.status
    );
}
