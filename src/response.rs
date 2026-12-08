use std::io::{self, Write};

use serde::Serialize;

use crate::error::Error;
use crate::world_state::WorldState;

#[derive(Serialize)]
#[serde(tag = "status", content = "payload", rename_all = "lowercase")]
pub enum Response {
    Ok(WorldState),
    Error(ErrorPayload),
}

impl Response {
    pub fn write_to(&self, mut writer: impl Write) -> io::Result<()> {
        serde_json::to_writer(&mut writer, self)?;
        writer.write_all(b"\n")?;
        writer.flush()
    }
}

impl From<Result<WorldState, Error>> for Response {
    fn from(result: Result<WorldState, Error>) -> Self {
        match result {
            Ok(state) => Response::Ok(state),
            Err(error) => Response::Error(ErrorPayload {
                message: error.to_string(),
            }),
        }
    }
}

#[derive(Serialize)]
pub struct ErrorPayload {
    pub message: String,
}

#[cfg(test)]
mod test {
    use std::collections::BTreeMap;

    use super::*;
    use crate::util::Tick;

    fn written(response: &Response) -> String {
        let mut buf = Vec::new();
        response.write_to(&mut buf).unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn ok_response_format() {
        assert_eq!(
            written(&Response::Ok(WorldState {
                tick: Tick(3),
                vessels: BTreeMap::new(),
                cargo: Vec::new(),
            })),
            "{\"status\":\"ok\",\"payload\":{\"tick\":3,\"vessels\":{},\"cargo\":[]}}\n"
        );
    }

    #[test]
    fn error_response_format() {
        assert_eq!(
            written(&Response::from(Err(Error::NotInitialized))),
            "{\"status\":\"error\",\"payload\":{\"message\":\"simulation not initialized\"}}\n"
        );
    }
}
