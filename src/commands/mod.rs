use crate::commands::{
    get_state_command::GetStateCommand, set_destination_command::SetDestinationCommand,
    tick_command::TickCommand,
};

mod get_state_command;
mod set_destination_command;
mod tick_command;

pub enum Command {
    Tick(TickCommand),
    SetDestination(SetDestinationCommand),
    GetState(GetStateCommand),
}
