//! Optional local stdin reader. There is no network endpoint for raw events.
use agentbase_backend::{
    activity::{Adapter, Consent, Kind, observe_origin, project_hook},
    local::{Project, now_ms},
    registry::Runtime,
    storage::Store,
};
use std::io::{self, BufRead, Read};
use std::path::{Path, PathBuf};

const LIMIT: u64 = 1024 * 1024;
const USAGE: &str = "Usage: agentbase-backend observe <codex|claude-code|claude-hook> --metadata-only [--checkout | --source-pid PID]";
const DENIED: &str =
    "Enable activity in this trusted project's Activity view before connecting a stream.";
const STOPPED: &str = "Collection stopped. Check project trust, consent and private storage.";
const INPUT: &str = "Expected one supported JSON Lines stream with a session start.";

#[cfg(target_os = "linux")]
use agentbase_backend::directories::grant;

#[cfg(not(target_os = "linux"))]
fn grant(home: &Path, parent: &Path) -> Option<String> {
    agentbase_backend::local::read_small(&home.join(".skillhub/trusted-dirs.json"), LIMIT)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<PathBuf>>(&bytes).ok())
        .is_some_and(|paths| paths.iter().any(|p| p == parent))
        .then(|| "legacy".to_owned())
}

// Check the original consent generation while waiting, before projecting a
// buffered record and again inside the store transaction. A fresh opt-in
// must not revive an older pipe, even if no line arrived between changes.
struct Input<'a> {
    home: &'a Path,
    parent: &'a Path,
    root: &'a Path,
    store: Store,
    permission: Consent,
    grant: String,
}

impl Input<'_> {
    fn check(&self) -> Result<(), &'static str> {
        if grant(self.home, self.parent).as_ref() != Some(&self.grant)
            || std::env::current_dir().map_err(|_| STOPPED)? != self.root
            || self.store.activity_permission().map_err(|_| STOPPED)? != self.permission
        {
            return Err(STOPPED);
        }
        Ok(())
    }
}

impl Read for Input<'_> {
    #[cfg(unix)]
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        if bytes.is_empty() {
            return Ok(0);
        }
        let stdin = io::stdin();
        let interval = Timespec {
            tv_sec: 1,
            tv_nsec: 0,
        };
        let mut fds = [PollFd::new(&stdin, PollFlags::IN)];
        loop {
            let ready = poll(&mut fds, Some(&interval))?;
            self.check().map_err(|_| io::ErrorKind::PermissionDenied)?;
            if ready != 0 {
                // Use the same descriptor for poll and read. A second
                // buffered reader could hide bytes from the next poll.
                return Ok(rustix::io::read(&stdin, bytes)?);
            }
        }
    }

    #[cfg(not(unix))]
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.check().map_err(|_| io::ErrorKind::PermissionDenied)?;
        io::stdin().read(bytes)
    }
}

fn input_error(error: io::Error) -> &'static str {
    if error.kind() == io::ErrorKind::PermissionDenied {
        STOPPED
    } else {
        INPUT
    }
}

pub fn run(args: &[String]) -> Result<(), &'static str> {
    let [command, runtime, flag, options @ ..] = args else {
        return Err(USAGE);
    };
    if command != "observe" || flag != "--metadata-only" {
        return Err(USAGE);
    }
    let hook_mode = runtime == "claude-hook";
    let runtime = match runtime.as_str() {
        "codex" => Runtime::Codex,
        "claude-code" | "claude-hook" => Runtime::ClaudeCode,
        _ => return Err(USAGE),
    };
    let source_pid = match options {
        [] => None,
        [flag] if !hook_mode && flag == "--checkout" => None,
        [flag, pid] if !hook_mode && cfg!(target_os = "linux") && flag == "--source-pid" => {
            Some(pid.parse::<u32>().ok().filter(|n| *n > 0).ok_or(USAGE)?)
        }
        _ => return Err(USAGE),
    };
    let root = std::env::current_dir().map_err(|_| DENIED)?;
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or(DENIED)?;
    let parent = root.parent().ok_or(DENIED)?;
    let grant = grant(&home, parent).ok_or(DENIED)?;
    let project = Project::open(parent, &root).map_err(|_| DENIED)?;
    let store = Store::open(&home, &project.workspace).map_err(|_| STOPPED)?;
    let permission = store.activity_permission().map_err(|_| DENIED)?;
    if (hook_mode || !options.is_empty()) && !permission.connections {
        return Err("Enable additional context in this project's Activity view first.");
    }
    let mut stream = io::BufReader::new(Input {
        home: &home,
        parent,
        root: &root,
        store,
        permission,
        grant,
    });
    if hook_mode {
        let mut input = Vec::new();
        stream
            .by_ref()
            .take(LIMIT + 1)
            .read_to_end(&mut input)
            .map_err(input_error)?;
        stream.get_ref().check()?;
        if let Some(hook) = project_hook(&project, &input).map_err(|_| INPUT)? {
            let now = now_ms().map_err(|_| STOPPED)?;
            let origin = hook.is_start().then(|| observe_origin(&project, None));
            stream
                .get_mut()
                .store
                .record_hook(permission, hook, now, origin.as_ref())
                .map_err(|_| STOPPED)?;
        }
        return Ok(());
    }
    let mut adapter = Adapter::new(runtime, project.workspace.clone()).map_err(|_| USAGE)?;
    let mut buffer = Vec::new();
    let mut observed = false;
    let mut invalid = false;
    loop {
        buffer.clear();
        let size = stream
            .by_ref()
            .take(LIMIT + 1)
            .read_until(b'\n', &mut buffer)
            .map_err(input_error)?;
        if size == 0 {
            break;
        }
        if size as u64 > LIMIT && buffer.last() != Some(&b'\n') {
            stream.skip_until(b'\n').map_err(input_error)?;
        }
        stream.get_ref().check()?;
        if buffer.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let now = now_ms().map_err(|_| STOPPED)?;
        let Ok(events) = adapter.ingest(&buffer, now) else {
            invalid = true;
            break;
        };
        let origin = (!options.is_empty() && events.iter().any(|e| e.kind == Kind::Started))
            .then(|| observe_origin(&project, source_pid));
        observed |= !events.is_empty();
        stream
            .get_mut()
            .store
            .append_observation(permission, &events, now, origin.as_ref())
            .map_err(|_| STOPPED)?;
    }
    let now = now_ms().map_err(|_| STOPPED)?;
    if let Some(ending) = adapter.finish(now) {
        stream.get_ref().check()?;
        stream
            .get_mut()
            .store
            .append_events(permission, &[ending], now)
            .map_err(|_| STOPPED)?;
    }
    if invalid || !observed {
        return Err(INPUT);
    }
    Ok(())
}
