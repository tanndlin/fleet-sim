use serde::Deserialize;

use crate::util::Tick;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GetStateAtCommand {
    pub tick: Tick,
}
