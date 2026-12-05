use std::io::{self, BufRead};

use crate::response::{ErrorPayload, Response};
use crate::world_state::WorldState;

mod commands;
mod response;
mod util;
mod world_state;

fn main() -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        Response::from(handle_input(&line)).write_to(&mut stdout)?;
    }
    Ok(())
}

fn handle_input(_line: &str) -> Result<WorldState, ErrorPayload> {
    todo!()
}

#[cfg(test)]
mod test {
    #[test]
    /// Validating CI
    #[allow(clippy::assertions_on_constants)]
    fn passes() {
        assert!(true);
    }
}
