use std::str::FromStr;

use serde::Deserialize;

use crate::error::Error;
use crate::util::{LocationIndex, Unchecked};

pub use crate::commands::{
    cargo_manifest_entry::CargoManifestEntry,
    dock_command::DockCommand,
    get_state_at_command::GetStateAtCommand,
    get_state_command::GetStateCommand,
    init_command::{InitCommand, VesselInit},
    load_command::LoadCommand,
    set_destination_command::SetDestinationCommand,
    swap_command::SwapCommand,
    tick_command::TickCommand,
    undock_command::UndockCommand,
    unload_command::UnloadCommand,
};

mod cargo_manifest_entry;
mod dock_command;
mod get_state_at_command;
mod get_state_command;
mod init_command;
mod load_command;
mod set_destination_command;
mod swap_command;
mod tick_command;
mod undock_command;
mod unload_command;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(
    tag = "command",
    content = "parameters",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Command {
    Init(InitCommand),
    Tick(TickCommand),
    SetDestination(SetDestinationCommand),
    GetState(GetStateCommand),
    GetStateAt(GetStateAtCommand),
    Dock(DockCommand),
    Undock(UndockCommand),
    Load(LoadCommand),
    Unload(UnloadCommand),
    Swap(SwapCommand),
}

fn check_destination(
    destination: LocationIndex<Unchecked>,
    locations: usize,
) -> Result<LocationIndex, Error> {
    destination
        .check(locations)
        .ok_or(Error::DestinationOutOfRange(destination.get()))
}

impl FromStr for Command {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        serde_json::from_str(s).map_err(|e| Error::InvalidCommand(e.to_string()))
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::util::Tick;

    #[test]
    fn parses_init() {
        let cmd: Command = r#"{"command":"init","parameters":{
            "travel_times":[[0,3],[3,0]],
            "dock_throughput":[1,2],
            "vessels":[{"id":"a","location":1}]
        }}"#
        .parse()
        .unwrap();

        assert_eq!(
            cmd,
            Command::Init(InitCommand {
                travel_times: vec![vec![Tick(0), Tick(3)], vec![Tick(3), Tick(0)]],
                dock_throughput: vec![1, 2],
                vessels: vec![VesselInit {
                    id: "a".to_string(),
                    location: LocationIndex::new(1),
                }],
                cargo_manifest: Vec::new(),
            })
        );
    }

    #[test]
    fn parses_tick() {
        let cmd: Command = r#"{"command":"tick","parameters":{}}"#.parse().unwrap();
        assert_eq!(cmd, Command::Tick(TickCommand::default()));
    }

    #[test]
    fn parses_tick_with_cargo_manifest() {
        let cmd: Command = r#"{"command":"tick","parameters":{
            "cargo_manifest":[{"location":0,"destination":1,"quantity":2}]
        }}"#
        .parse()
        .unwrap();

        assert_eq!(
            cmd,
            Command::Tick(TickCommand {
                cargo_manifest: vec![CargoManifestEntry {
                    location: LocationIndex::new(0),
                    destination: LocationIndex::new(1),
                    quantity: 2,
                }],
            })
        );
    }

    #[test]
    fn parses_get_state() {
        let cmd: Command = r#"{"command":"get_state","parameters":{}}"#.parse().unwrap();
        assert_eq!(cmd, Command::GetState(GetStateCommand {}));
    }

    #[test]
    fn parses_get_state_at() {
        let cmd: Command = r#"{"command":"get_state_at","parameters":{"tick":5}}"#
            .parse()
            .unwrap();
        assert_eq!(
            cmd,
            Command::GetStateAt(GetStateAtCommand { tick: Tick(5) })
        );
    }

    #[test]
    fn rejects_negative_tick() {
        let result = r#"{"command":"get_state_at","parameters":{"tick":-1}}"#.parse::<Command>();
        assert!(matches!(result, Err(Error::InvalidCommand(_))));
    }

    #[test]
    fn parses_set_destination() {
        let cmd: Command =
            r#"{"command":"set_destination","parameters":{"vessel_id":"a","destination":2}}"#
                .parse()
                .unwrap();

        assert_eq!(
            cmd,
            Command::SetDestination(SetDestinationCommand {
                vessel_id: "a".to_string(),
                destination: LocationIndex::new(2),
            })
        );
    }

    #[test]
    fn parses_dock() {
        let cmd: Command = r#"{"command":"dock","parameters":{"vessel_id":"a"}}"#
            .parse()
            .unwrap();
        assert_eq!(
            cmd,
            Command::Dock(DockCommand {
                vessel_id: "a".to_string(),
            })
        );
    }

    #[test]
    fn parses_undock() {
        let cmd: Command = r#"{"command":"undock","parameters":{"vessel_id":"a"}}"#
            .parse()
            .unwrap();
        assert_eq!(
            cmd,
            Command::Undock(UndockCommand {
                vessel_id: "a".to_string(),
            })
        );
    }

    #[test]
    fn parses_load() {
        let cmd: Command = r#"{"command":"load","parameters":{"vessel_id":"a","destination":2}}"#
            .parse()
            .unwrap();
        assert_eq!(
            cmd,
            Command::Load(LoadCommand {
                vessel_id: "a".to_string(),
                destination: LocationIndex::new(2),
            })
        );
    }

    #[test]
    fn parses_unload() {
        let cmd: Command = r#"{"command":"unload","parameters":{"vessel_id":"a","destination":2}}"#
            .parse()
            .unwrap();
        assert_eq!(
            cmd,
            Command::Unload(UnloadCommand {
                vessel_id: "a".to_string(),
                destination: LocationIndex::new(2),
            })
        );
    }

    #[test]
    fn parses_swap() {
        let cmd: Command = r#"{"command":"swap","parameters":{
            "vessel_id":"a","load_destination":1,"unload_destination":2
        }}"#
        .parse()
        .unwrap();
        assert_eq!(
            cmd,
            Command::Swap(SwapCommand {
                vessel_id: "a".to_string(),
                load_destination: LocationIndex::new(1),
                unload_destination: LocationIndex::new(2),
            })
        );
    }

    #[test]
    fn rejects_unknown_command() {
        assert!(
            "{\"command\":\"fly\",\"parameters\":{}}"
                .parse::<Command>()
                .is_err()
        );
    }

    #[test]
    fn rejects_missing_parameters() {
        assert!("{\"command\":\"tick\"}".parse::<Command>().is_err());
    }

    #[test]
    fn rejects_unknown_parameter() {
        let result = r#"{"command":"set_destination","parameters":{"vessel_id":"a","location":2}}"#
            .parse::<Command>();
        assert!(result.is_err());
    }

    #[test]
    fn rejects_unknown_top_level_field() {
        let result = r#"{"command":"tick","parameters":{},"extra":1}"#.parse::<Command>();
        assert!(result.is_err());
    }

    #[test]
    fn rejects_negative_location() {
        let result =
            r#"{"command":"set_destination","parameters":{"vessel_id":"a","destination":-1}}"#
                .parse::<Command>();
        assert!(result.is_err());
    }

    #[test]
    fn rejects_malformed_json() {
        assert!("not json".parse::<Command>().is_err());
    }
}
