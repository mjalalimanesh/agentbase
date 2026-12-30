//! Optional start-time evidence. Never enumerate processes, run Git or read
//! command lines, environment strings, refs, remotes or configuration.
use crate::local::{Project, read_small};
use crate::model::{ResourceId, Workspace, WorktreeId};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Origin {
    pub worktree_id: Option<WorktreeId>,
    pub branch: Option<ResourceId>,
    // A project-scoped checkout identity. Never return a common repository
    // key in an activity feed, including across two consenting checkouts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout_id: Option<ResourceId>,
    pub process: Option<Process>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Process {
    pub id: ResourceId,
    pub environment: ResourceId,
}

fn single_line(path: &Path) -> Option<String> {
    let mut value = String::from_utf8(read_small(path, 4096).ok()?).ok()?;
    if value.ends_with('\n') {
        value.pop();
    }
    if value.ends_with('\r') {
        value.pop();
    }
    (!value.is_empty() && !value.chars().any(char::is_control)).then_some(value)
}

// Linked worktrees have a private HEAD in a different checkout. Require
// a bidirectional link and a same-parent main checkout. No path supplied by
// a .git file may escape the trusted root, including through symlinks.
fn git_dir(root: &Path) -> Option<PathBuf> {
    let git = root.join(".git");
    if std::fs::symlink_metadata(&git).ok()?.is_dir() {
        return Some(git);
    }
    let pointer = single_line(&git)?;
    let path = Path::new(pointer.strip_prefix("gitdir: ")?);
    let parts: Vec<_> = path
        .strip_prefix(root.parent()?)
        .ok()?
        .components()
        .collect();
    let [
        Component::Normal(main),
        Component::Normal(g),
        Component::Normal(w),
        Component::Normal(_),
    ] = parts.as_slice()
    else {
        return None;
    };
    if *g != ".git" || *w != "worktrees" || Some(*main) == root.file_name() {
        return None;
    }
    let reverse = single_line(&path.join("gitdir"))?;
    (Path::new(&reverse) == git).then(|| path.to_owned())
}

fn checkout(project: &Project) -> Option<(WorktreeId, Option<ResourceId>)> {
    let dir = git_dir(&project.root)?;
    let head = single_line(&dir.join("HEAD"))?;
    let branch = head
        .strip_prefix("ref: refs/heads/")
        .filter(|name| {
            !name.contains("..")
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"/.-_".contains(&c))
                && !name.ends_with('.')
                && name
                    .split('/')
                    .all(|p| !p.is_empty() && !p.starts_with('.') && !p.ends_with(".lock"))
        })
        .map(|name| project.workspace.resource(&format!("branch/v1/{name}")));
    let detached = matches!(head.len(), 40 | 64) && head.bytes().all(|b| b.is_ascii_hexdigit());
    if branch.is_none() && !detached {
        return None;
    }
    let worktree = Workspace::new(&project.root, Some(&project.root)).worktree_id?;
    Some((worktree, branch))
}

/// The checkout belongs to the selected project. Only associate the producer
/// when two samples identify the same process holding the reader's pipe.
pub fn observe_origin(project: &Project, source_pid: Option<u32>) -> Origin {
    let sample = || source_pid.and_then(|pid| process(project, pid));
    let first = sample();
    let head = checkout(project);
    let identity = binding(project);
    let process = first.filter(|p| Some(p) == sample().as_ref());
    let (worktree_id, branch) = match head.filter(|h| Some(h) == checkout(project).as_ref()) {
        Some((id, branch)) => (Some(id), branch),
        None => (None, None),
    };
    Origin {
        checkout_id: identity
            .filter(|first| worktree_id.is_some() && Some(first) == binding(project).as_ref())
            .map(|b| b.checkout),
        worktree_id,
        branch,
        process,
    }
}

#[cfg(not(target_os = "linux"))]
fn process(_: &Project, _: u32) -> Option<Process> {
    None
}

#[cfg(target_os = "linux")]
fn start_ticks(bytes: &[u8]) -> Option<u64> {
    // The executable name can contain spaces, parentheses and non-UTF8 bytes.
    let after = bytes.iter().rposition(|b| *b == b')')? + 1;
    let field = bytes[after..]
        .split(u8::is_ascii_whitespace)
        .filter(|v| !v.is_empty())
        .nth(19)?;
    std::str::from_utf8(field).ok()?.parse().ok()
}

#[cfg(target_os = "linux")]
fn process(project: &Project, pid: u32) -> Option<Process> {
    use rustix::process::geteuid;
    use std::fs;
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let dir = PathBuf::from(format!("/proc/{pid}"));
    if fs::metadata(&dir).ok()?.uid() != geteuid().as_raw() {
        return None;
    }
    let identity = |path: &Path| {
        let m = fs::metadata(path).ok()?;
        Some((m.dev(), m.ino()))
    };
    let stdout = dir.join("fd/1");
    let stdin = Path::new("/proc/self/fd/0");
    if !fs::metadata(stdin).ok()?.file_type().is_fifo()
        || !fs::read_link(stdin)
            .ok()?
            .as_os_str()
            .as_encoded_bytes()
            .starts_with(b"pipe:[")
        || identity(stdin)? != identity(&stdout)?
        || identity(&dir.join("cwd"))? != identity(&project.root)?
        || fs::read_link(dir.join("cwd")).ok()? != project.root
    {
        return None;
    }
    let flags = fs::read_to_string(dir.join("fdinfo/1")).ok()?;
    let mode = flags.lines().find_map(|line| line.strip_prefix("flags:"))?;
    if u32::from_str_radix(mode.trim(), 8).ok()? & 3 != 1 {
        return None;
    }
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    if boot.trim().len() != 36 {
        return None;
    }
    let ticks = start_ticks(&fs::read(dir.join("stat")).ok()?)?;
    let mount = identity(&dir.join("ns/mnt"))?;
    let namespace = identity(&dir.join("ns/pid"))?;
    Some(process_ids(
        &project.workspace,
        boot.trim(),
        mount,
        namespace,
        pid,
        ticks,
    ))
}

#[cfg(target_os = "linux")]
fn process_ids(
    workspace: &Workspace,
    boot: &str,
    mount: (u64, u64),
    namespace: (u64, u64),
    pid: u32,
    ticks: u64,
) -> Process {
    let environment = workspace.resource(&format!("linux/v1/{boot}/{mount:?}/{namespace:?}"));
    let id = workspace.resource(&format!(
        "process/v1/{}/{pid}/{ticks}",
        environment.as_str()
    ));
    Process { id, environment }
}

/// A second namespace exclusively for comparing snapshots. It has no store.
/// The checkout fingerprint is local to one project and pins its directory,
/// private Git directory and main repository directory at observation time.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Binding {
    pub repository: Workspace,
    pub checkout: ResourceId,
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn binding(_: &Project) -> Option<Binding> {
    None
}

#[cfg(target_os = "linux")]
pub(crate) fn binding(project: &Project) -> Option<Binding> {
    use crate::local::open_directory;
    use crate::model::ProjectId;
    use std::os::unix::fs::MetadataExt;
    let directory = |path: &Path| -> Option<ResourceId> {
        let stat = open_directory(path).ok()?.metadata().ok()?;
        let created = stat
            .created()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        Some(ResourceId::derive(&[
            b"git-directory/v1",
            path.as_os_str().as_encoded_bytes(),
            &stat.dev().to_le_bytes(),
            &stat.ino().to_le_bytes(),
            &created.as_nanos().to_le_bytes(),
        ]))
    };
    let dir = git_dir(&project.root)?;
    let common = if dir == project.root.join(".git") {
        &dir
    } else {
        // Support the default absolute gitfile and relative commondir layout
        // only. Never resolve client-controlled parent components.
        if single_line(&dir.join("commondir"))? != "../.." {
            return None;
        }
        dir.parent()?.parent()?
    };
    if !std::fs::symlink_metadata(common.join("commondir"))
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        return None;
    }
    // Require a plausible main repository as well as a valid private HEAD.
    single_line(&common.join("HEAD"))?;
    open_directory(&common.join("objects")).ok()?;
    checkout(project)?;
    let repository = Workspace {
        project_id: ProjectId::derive(&[
            b"worktree-comparison/v1",
            directory(common)?.as_str().as_bytes(),
        ]),
        worktree_id: None,
    };
    let checkout = project.workspace.resource(&format!(
        "checkout/v1/{}/{}/{}",
        repository.project_id.as_str(),
        directory(&dir)?.as_str(),
        directory(&project.root)?.as_str()
    ));
    Some(Binding {
        repository,
        checkout,
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn reused_pid_different_boot_and_other_namespaces_never_reuse_process_identity() {
        let workspace = Workspace::new(Path::new("/example"), None);
        let ids =
            |boot, mount, pid, start| process_ids(&workspace, boot, (1, mount), (2, 7), pid, start);
        let p = ids("one", 1, 303, 10);
        assert_eq!(p.environment, ids("one", 1, 304, 11).environment);
        assert_ne!(p.id, ids("one", 1, 303, 11).id);
        assert_ne!(p.id, ids("one", 1, 304, 10).id);
        assert_ne!(p.environment, ids("two", 1, 303, 10).environment);
        assert_ne!(p.id, ids("two", 1, 303, 10).id);
        assert_ne!(p.id, ids("one", 2, 303, 10).id);
        let input =
            b"303 (strange )name \xFF) S 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 98765 23";
        assert_eq!(start_ticks(input), Some(98765));
        assert_eq!(start_ticks(b"303 (truncated) S 4"), None);
    }
}
