//! One request per process over private pipes owned by the authenticated host.
//! No listener, command-line paths, prompts, credentials or diagnostics.
#![forbid(unsafe_code)]

use agentbase_backend::{
    comparison::compare,
    history::Snapshot,
    inventory,
    local::{LocalError, Project, now_ms},
    registry::REGISTRY,
    settings,
    storage::{Store, StoreError},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, Read};
use std::path::PathBuf;
use thiserror::Error;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "action", deny_unknown_fields)]
enum Request {
    Registry {
        version: u8,
    },
    Project {
        version: u8,
        parent: PathBuf,
        project: PathBuf,
        operation: Operation,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "type", deny_unknown_fields)]
enum Operation {
    Inventory {},
    Settings {},
    History {},
    Capture {},
    Compare { from: i64, to: Option<i64> },
    Purge { through: i64 },
}

#[derive(Debug, Error)]
enum Error {
    #[error(transparent)]
    Local(#[from] LocalError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("Invalid request")]
    Invalid,
}

impl Error {
    fn response(&self) -> Value {
        let code = match self {
            Error::Local(LocalError::Untrusted) | Error::Store(StoreError::WrongWorkspace) => 403,
            Error::Local(LocalError::Missing) | Error::Store(StoreError::Missing) => 404,
            Error::Invalid => 400,
            _ => 503,
        };
        json!({ "version": 1, "status": code, "error": self.to_string() })
    }
}

fn handle(request: Request) -> Result<Value, Error> {
    let (root, op) = match request {
        Request::Registry { version: 1 } => return Ok(json!(REGISTRY)),
        Request::Project {
            version: 1,
            parent,
            project,
            operation,
        } => (Project::open(&parent, &project)?, operation),
        _ => return Err(Error::Invalid),
    };
    if matches!(op, Operation::Inventory {}) {
        return Ok(json!({
            "enabled": true,
            "inventory": inventory::scan(&root)?,
            "historySupported": cfg!(unix),
        }));
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .ok_or(StoreError::UnsafePath)?;
    if matches!(op, Operation::Settings {}) {
        return Ok(json!(settings::inspect(&root, &home)?));
    }
    let mut store = Store::open(&home, &root.workspace)?;
    let now = now_ms()?;
    match op {
        Operation::History {} => Ok(json!(store.list(now)?)),
        Operation::Capture {} => {
            let inventory = inventory::scan(&root)?;
            let saved = store.save(
                &Snapshot::from(&inventory).with_permissions(&settings::inspect(&root, &home)?),
            )?;
            Ok(json!({ "snapshot": saved, "inventory": inventory }))
        }
        Operation::Compare { from, to } if from > 0 && to.is_none_or(|id| id > 0) => {
            let before = store.load(from, now)?;
            let after = match to {
                Some(id) => store.load(id, now)?,
                None => Snapshot::from(&inventory::scan(&root)?)
                    .with_permissions(&settings::inspect(&root, &home)?),
            };
            Ok(json!(compare(&before, &after)?))
        }
        Operation::Purge { through } if through > 0 => {
            Ok(json!({ "deleted": store.purge_history(through)? }))
        }
        _ => Err(Error::Invalid),
    }
}

fn main() {
    const LIMIT: u64 = 1024 * 1024;
    let mut input = Vec::new();
    let result = match io::stdin().take(LIMIT + 1).read_to_end(&mut input) {
        Ok(n) if n <= LIMIT as usize => serde_json::from_slice(&input)
            .map_err(|_| Error::Invalid)
            .and_then(handle),
        _ => Err(Error::Invalid),
    };
    let output = match result {
        Ok(data) => json!({ "version": 1, "data": data }),
        Err(error) => error.response(),
    };
    if serde_json::to_writer(io::stdout().lock(), &output).is_err() {
        std::process::exit(1);
    }
}
