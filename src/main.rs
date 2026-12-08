use std::io::{self, BufRead, Write};

use crate::commands::Command;
use crate::response::{ErrorPayload, Response};
use crate::simulation::Simulation;
use crate::world_state::WorldState;

mod commands;
mod response;
mod simulation;
mod util;
mod world_state;

fn main() -> io::Result<()> {
    run(io::stdin().lock(), io::stdout().lock())
}

fn run(input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut lines = lines(input);
    let Some(mut simulation) = wait_for_init(&mut lines, &mut output)? else {
        return Ok(());
    };
    for line in lines {
        Response::from(handle_input(&mut simulation, &line?)).write_to(&mut output)?;
    }
    Ok(())
}

/// Decodes lossily so invalid UTF-8 gets an error response instead of ending the process.
fn lines(input: impl BufRead) -> impl Iterator<Item = io::Result<String>> {
    input
        .split(b'\n')
        .map(|bytes| bytes.map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned()))
        .filter(|line| !matches!(line, Ok(line) if line.is_empty()))
}

/// Returns `None` if input ends before a valid `init`, which is a clean exit, not an error.
fn wait_for_init(
    lines: &mut impl Iterator<Item = io::Result<String>>,
    output: &mut impl Write,
) -> io::Result<Option<Simulation>> {
    for line in lines {
        let result = match line?.parse::<Command>() {
            Ok(Command::Init(command)) => Simulation::try_from(command),
            Ok(_) => Err("simulation not initialized".to_string()),
            Err(message) => Err(message),
        };
        match result {
            Ok(simulation) => {
                Response::Ok(simulation.state().clone()).write_to(&mut *output)?;
                return Ok(Some(simulation));
            }
            Err(message) => Response::Error(message.into()).write_to(&mut *output)?,
        }
    }
    Ok(None)
}

fn handle_input(simulation: &mut Simulation, line: &str) -> Result<WorldState, ErrorPayload> {
    let state = match line.parse::<Command>()? {
        Command::Init(_) => return Err("simulation already initialized".into()),
        Command::Tick(command) => simulation.tick(command)?,
        Command::SetDestination(command) => simulation.set_destination(command)?,
        Command::GetState(_) => simulation.state(),
        Command::Dock(command) => simulation.dock(command)?,
        Command::Undock(command) => simulation.undock(command)?,
        Command::Load(command) => simulation.load(command)?,
        Command::Unload(command) => simulation.unload(command)?,
        Command::Swap(command) => simulation.swap(command)?,
    };
    Ok(state.clone())
}

#[cfg(test)]
mod test {
    use super::*;

    fn responses(input: &[u8]) -> Vec<serde_json::Value> {
        let mut output = Vec::new();
        run(input, &mut output).unwrap();
        String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn invalid_utf8_is_an_error_response() {
        let out = responses(b"\xff\xfe\n");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["status"], "error");
    }

    #[test]
    fn keeps_going_after_invalid_utf8() {
        let out = responses(b"\xff\nnot json\n");
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|r| r["status"] == "error"));
    }

    #[test]
    fn skips_blank_lines() {
        let out = responses(b"\n   \r\n\nnot json\r\n\n");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["status"], "error");
    }

    #[test]
    fn no_input_no_output() {
        assert_eq!(responses(b""), Vec::<serde_json::Value>::new());
    }

    #[test]
    /// Validating CI
    #[allow(clippy::assertions_on_constants)]
    fn passes() {
        assert!(true);
    }
}
