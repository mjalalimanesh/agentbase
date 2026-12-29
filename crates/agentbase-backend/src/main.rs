//! One request per process, over private pipes owned by the authenticated host.
//! No listener, command-line paths, prompt content, credentials or diagnostics.
#![forbid(unsafe_code)]

use agentbase_backend::{
    inventory,
    local::{LocalError, Project},
    registry::REGISTRY,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, Read};
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "action", deny_unknown_fields)]
enum Request {
    Registry,
    Inventory { parent: PathBuf, project: PathBuf },
}

fn handle(request: Request) -> Result<Value, LocalError> {
    match request {
        Request::Registry => Ok(json!(REGISTRY)),
        Request::Inventory { parent, project } => {
            let root = Project::open(&parent, &project)?;
            Ok(json!(inventory::scan(&root)?))
        }
    }
}

fn main() {
    const LIMIT: u64 = 1024 * 1024;
    let mut input = Vec::new();
    let output = match io::stdin().take(LIMIT + 1).read_to_end(&mut input) {
        Ok(n) if n <= LIMIT as usize => match serde_json::from_slice::<Request>(&input) {
            Ok(request) => match handle(request) {
                Ok(data) => json!({ "data": data }),
                Err(error) => json!({ "error": error.to_string() }),
            },
            Err(_) => json!({ "error": "Invalid request" }),
        },
        _ => json!({ "error": "Invalid request" }),
    };
    if serde_json::to_writer(io::stdout().lock(), &output).is_err() {
        std::process::exit(1);
    }
}
