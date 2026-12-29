//! Optional local stdin reader. There is no network endpoint for raw events.
use agentbase_backend::{
    activity::Adapter,
    local::{Project, now_ms, read_small},
    registry::Runtime,
    storage::Store,
};
use std::io::{self, BufRead, Read};
use std::path::{Path, PathBuf};

const LIMIT: u64 = 1024 * 1024;
const USAGE: &str = "Usage: agentbase-backend observe <codex|claude-code> --metadata-only";
const DENIED: &str =
    "Enable activity in this trusted project's Activity view before connecting a stream.";
const STOPPED: &str = "Collection stopped. Check project trust, consent and private storage.";
const INPUT: &str = "Expected one supported JSON Lines stream with a session start.";

fn trusted(home: &Path, parent: &Path) -> bool {
    read_small(&home.join(".skillhub/trusted-dirs.json"), LIMIT)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<PathBuf>>(&bytes).ok())
        .is_some_and(|paths| paths.iter().any(|p| p == parent))
}

pub fn run(args: &[String]) -> Result<(), &'static str> {
    let [command, runtime, flag] = args else {
        return Err(USAGE);
    };
    if command != "observe" || flag != "--metadata-only" {
        return Err(USAGE);
    }
    let runtime = match runtime.as_str() {
        "codex" => Runtime::Codex,
        "claude-code" => Runtime::ClaudeCode,
        _ => return Err(USAGE),
    };
    let root = std::env::current_dir().map_err(|_| DENIED)?;
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or(DENIED)?;
    let parent = root.parent().ok_or(DENIED)?;
    if !trusted(&home, parent) {
        return Err(DENIED);
    }
    let project = Project::open(parent, &root).map_err(|_| DENIED)?;
    let mut store = Store::open(&home, &project.workspace).map_err(|_| STOPPED)?;
    let permission = store.activity_permission().map_err(|_| DENIED)?;
    let mut adapter = Adapter::new(runtime, project.workspace).map_err(|_| USAGE)?;
    let mut stream = io::stdin().lock();
    let mut buffer = Vec::new();
    let mut observed = false;
    let mut invalid = false;
    loop {
        buffer.clear();
        let size = stream
            .by_ref()
            .take(LIMIT + 1)
            .read_until(b'\n', &mut buffer)
            .map_err(|_| INPUT)?;
        if size == 0 {
            break;
        }
        if size as u64 > LIMIT && buffer.last() != Some(&b'\n') {
            stream.skip_until(b'\n').map_err(|_| INPUT)?;
        }
        if buffer.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let now = now_ms().map_err(|_| STOPPED)?;
        if !trusted(&home, parent) {
            return Err(STOPPED);
        }
        let Ok(events) = adapter.ingest(&buffer, now) else {
            invalid = true;
            break;
        };
        observed |= !events.is_empty();
        store
            .append_events(permission, &events, now)
            .map_err(|_| STOPPED)?;
    }
    let now = now_ms().map_err(|_| STOPPED)?;
    if let Some(ending) = adapter.finish(now) {
        if !trusted(&home, parent) {
            return Err(STOPPED);
        }
        store
            .append_events(permission, &[ending], now)
            .map_err(|_| STOPPED)?;
    }
    if invalid || !observed {
        return Err(INPUT);
    }
    Ok(())
}
