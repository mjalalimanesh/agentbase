//! Reproduce the documented skills-lock v2 format on bounded regular trees.
//! A second digest covers exact file bytes for private local pins. Never
//! compare a partial or ambiguous traversal against an expected value.
use crate::local::{read_small, relative_name};
use crate::model::DigestId;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const MAX_FILES: usize = 512;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 12;

pub struct Budget {
    pub entries: usize,
    pub bytes: usize,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            entries: 12000,
            bytes: 64 * 1024 * 1024,
        }
    }
}

pub struct Digests {
    pub exact: DigestId,
    pub skills_v2: DigestId,
    pub files: usize,
}

// Pin the directory while iterating on Linux. Reopen each individual file
// through the no-follow component walker before reading it.
pub(super) fn children(root: &Path, limit: usize) -> io::Result<Vec<(String, fs::FileType)>> {
    #[cfg(target_os = "linux")]
    let entries = {
        use std::os::fd::AsRawFd;
        let dir = crate::local::open_directory(root)?;
        fs::read_dir(format!("/proc/self/fd/{}", dir.as_raw_fd()))?
    };
    #[cfg(not(target_os = "linux"))]
    let entries = {
        if fs::canonicalize(root)? != root {
            return Err(io::ErrorKind::InvalidData.into());
        }
        fs::read_dir(root)?
    };
    let mut found = vec![];
    for row in entries {
        if found.len() >= limit {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let entry = row?;
        let name = entry.file_name();
        let name = relative_name(Path::new(&name)).ok_or(io::ErrorKind::InvalidData)?;
        if name.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        found.push((name, entry.file_type()?));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}

fn walk(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<PathBuf>,
    budget: &mut Budget,
) -> Option<()> {
    if depth > MAX_DEPTH || budget.entries == 0 {
        return None;
    }
    let entries = children(&root.join(dir), MAX_FILES.min(budget.entries)).ok()?;
    budget.entries = budget.entries.checked_sub(entries.len())?;
    for (name, kind) in entries {
        if name == ".git" {
            continue;
        }
        let path = dir.join(name);
        if kind.is_file() {
            if out.len() >= MAX_FILES {
                return None;
            }
            out.push(path);
        } else if kind.is_dir() {
            walk(root, &path, depth + 1, out, budget)?;
        } else {
            return None;
        }
    }
    Some(())
}

fn add(hasher: &mut Sha256, path: &str, bytes: &[u8]) {
    hasher.update(path.as_bytes());
    hasher.update([0]);
    hasher.update(bytes.len().to_string().as_bytes());
    hasher.update([0]);
    hasher.update(bytes);
}

pub fn compute(root: &Path, budget: &mut Budget) -> Option<Digests> {
    let mut files = vec![];
    walk(root, Path::new(""), 0, &mut files, budget)?;
    let mut names = files
        .iter()
        .map(|path| relative_name(path))
        .collect::<Option<Vec<_>>>()?;
    names.sort();
    let mut exact = Sha256::new();
    exact.update(b"agentbase-bundle/v1\0");
    let mut normalized = Sha256::new();
    let mut bytes_left = MAX_BYTES;
    for name in &names {
        let mut bytes = read_small(&root.join(name), bytes_left.min(budget.bytes) as u64).ok()?;
        bytes_left = bytes_left.checked_sub(bytes.len())?;
        budget.bytes = budget.bytes.checked_sub(bytes.len())?;
        add(&mut exact, name, &bytes);
        if name
            .split('/')
            .any(|n| matches!(n, "metadata.json" | "__pycache__" | "__pypackages__"))
        {
            continue;
        }
        if !bytes.contains(&0) && bytes.contains(&b'\r') {
            let mut i = 0;
            for j in 0..bytes.len() {
                if bytes[j] == b'\r' && bytes.get(j + 1) == Some(&b'\n') {
                    continue;
                }
                bytes[i] = bytes[j];
                i += 1;
            }
            bytes.truncate(i);
        }
        add(&mut normalized, name, &bytes);
    }
    Some(Digests {
        files: names.len(),
        exact: DigestId::try_from(format!("{:x}", exact.finalize())).ok()?,
        skills_v2: DigestId::try_from(format!("{:x}", normalized.finalize())).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upstream_v2_vectors_and_exact_bytes() {
        let root = tempfile::tempdir().unwrap();
        let compute_digest = || compute(root.path(), &mut Budget::default()).unwrap();
        fs::write(root.path().join("SKILL.md"), b"# hi\n").unwrap();
        let unix = compute_digest();
        assert_eq!(
            unix.skills_v2.as_str(),
            "93c36952d8843b33e68ae970ebabcc03e1687c9bb0dd1ecaf357060318952f55"
        );
        fs::write(root.path().join("SKILL.md"), b"# hi\r\n").unwrap();
        let windows = compute_digest();
        assert_eq!(unix.skills_v2, windows.skills_v2);
        assert_ne!(unix.exact, windows.exact);
        fs::create_dir(root.path().join("docs")).unwrap();
        fs::write(root.path().join("SKILL.md"), b"a\n").unwrap();
        fs::write(root.path().join("docs/b.md"), b"b\n").unwrap();
        fs::write(root.path().join("metadata.json"), b"{}").unwrap();
        let both = compute_digest();
        assert_eq!(
            both.skills_v2.as_str(),
            "b22c4d22aa319d2924312fa18fcbfedc88fa89c74dbd8f298c683e1caf7b7f24"
        );
        fs::write(root.path().join("docs/b.md"), b"b\0\r\n").unwrap();
        let binary = compute_digest();
        fs::write(root.path().join("docs/b.md"), b"b\0\n").unwrap();
        assert_ne!(binary.skills_v2, compute_digest().skills_v2);
    }
}
