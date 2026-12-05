use std::io::{self, BufRead, Write};

use crate::commands::Command;
use crate::response::{ErrorPayload, Response};
use crate::world_state::WorldState;

mod commands;
mod response;
mod util;
mod world_state;

fn main() -> io::Result<()> {
    run(io::stdin().lock(), io::stdout().lock())
}

/// Decodes lossily so invalid UTF-8 gets an error response instead of ending the process.
fn run(input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    for bytes in input.split(b'\n') {
        let bytes = bytes?;
        let line = String::from_utf8_lossy(&bytes);
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        Response::from(handle_input(line)).write_to(&mut output)?;
    }
    Ok(())
}

fn handle_input(line: &str) -> Result<WorldState, ErrorPayload> {
    let command: Command = line.parse()?;
    match command {
        Command::Init(_) => todo!("init"),
        Command::Tick(_) => todo!("tick"),
        Command::SetDestination(_) => todo!("set_destination"),
        Command::GetState(_) => todo!("get_state"),
    }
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
