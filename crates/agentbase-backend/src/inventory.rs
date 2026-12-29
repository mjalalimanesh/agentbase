//! Passive project skill adapter. Group roots before walking them, then attach
//! consumers to canonical files. A declaration cannot verify a running session.
use crate::local::{LocalError, Project, now_ms, read_small, relative_name};
use crate::model::{Consumer, ContentId, Resource, Workspace};
use crate::registry::{REGISTRY, Runtime, SHARED};
use crate::{Presence, Signal};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 5;
const MAX_ENTRIES: usize = 10_000;
const MAX_BUNDLES: usize = 1000;
const MAX_FILE: u64 = 1024 * 1024;
const MAX_GAPS: usize = 100;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub workspace: Workspace,
    pub observed_at: u64,
    pub skills: Vec<Skill>,
    pub presence: BTreeMap<Runtime, Presence>,
    pub gaps: Vec<Gap>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub resource: Resource,
    #[serde(skip_serializing)]
    pub content_id: ContentId,
    pub has_scripts: bool,
    pub has_assets: bool,
    pub has_references: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Gap {
    pub path: String,
    pub reason: Reason,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    BrokenLink,
    OutsideScope,
    InvalidPath,
    InvalidMetadata,
    Unreadable,
    DepthLimit,
    SizeLimit,
    Cycle,
}

pub fn scan(project: &Project) -> Result<Inventory, LocalError> {
    let mut roots = BTreeMap::<&str, Vec<Runtime>>::new();
    for agent in REGISTRY {
        for &root in agent.project_roots {
            roots.entry(root).or_default().push(agent.id);
        }
    }
    let mut scan = Scan {
        project,
        roots,
        skills: BTreeMap::new(),
        gaps: Vec::new(),
        visited: 0,
        truncated: false,
    };
    for root in scan.roots.keys().copied().collect::<Vec<_>>() {
        scan.walk(Path::new(root), root, &mut BTreeSet::new(), 0);
    }
    let skills: Vec<_> = scan.skills.into_values().collect();
    let presence = REGISTRY
        .iter()
        .map(|r| {
            let signals = skills
                .iter()
                .flat_map(|s| &s.resource.consumers)
                .filter(|c| c.runtime == r.id)
                .map(|c| {
                    if c.shared {
                        Signal::SharedResource
                    } else {
                        Signal::AgentConfiguration
                    }
                });
            (r.id, Presence::from_signals(signals))
        })
        .collect();
    Ok(Inventory {
        workspace: project.workspace.clone(),
        observed_at: now_ms()?,
        skills,
        presence,
        gaps: scan.gaps,
        truncated: scan.truncated,
    })
}

struct Scan<'a> {
    project: &'a Project,
    roots: BTreeMap<&'static str, Vec<Runtime>>,
    skills: BTreeMap<String, Skill>,
    gaps: Vec<Gap>,
    visited: usize,
    truncated: bool,
}

impl Scan<'_> {
    fn gap(&mut self, path: &Path, reason: Reason) {
        if self.gaps.len() >= MAX_GAPS {
            self.truncated = true;
            return;
        }
        self.gaps.push(Gap {
            path: relative_name(path).unwrap_or_default(),
            reason,
        });
    }

    fn resolve_dir(&mut self, path: &Path, optional: bool) -> Option<PathBuf> {
        let full = self.project.root.join(path);
        let canonical = match fs::canonicalize(&full) {
            Ok(p) => p,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !optional || fs::symlink_metadata(&full).is_ok() {
                    self.gap(path, Reason::BrokenLink);
                }
                return None;
            }
            Err(_) => {
                self.gap(path, Reason::Unreadable);
                return None;
            }
        };
        if !canonical
            .strip_prefix(&self.project.root)
            .is_ok_and(|p| self.roots.keys().any(|root| p.starts_with(root)))
        {
            self.gap(path, Reason::OutsideScope);
            return None;
        }
        if !canonical.is_dir() {
            self.gap(path, Reason::InvalidPath);
            return None;
        }
        Some(canonical)
    }

    fn walk(&mut self, path: &Path, root: &str, ancestors: &mut BTreeSet<PathBuf>, depth: usize) {
        if self.truncated {
            return;
        }
        let Some(dir) = self.resolve_dir(path, depth == 0) else {
            return;
        };
        if ancestors.contains(&dir) {
            self.gap(path, Reason::Cycle);
            return;
        }
        if depth > 0 {
            match fs::symlink_metadata(dir.join("SKILL.md")) {
                Ok(meta) if meta.is_file() => {
                    self.bundle(root, path, &dir, depth);
                    return;
                }
                Ok(_) => {
                    self.gap(path, Reason::InvalidPath);
                    return;
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => {
                    self.gap(path, Reason::Unreadable);
                    return;
                }
            }
        }
        if depth > MAX_DEPTH {
            self.gap(path, Reason::DepthLimit);
            return;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            self.gap(path, Reason::Unreadable);
            return;
        };
        let mut children = Vec::new();
        for entry in entries {
            self.visited += 1;
            if self.visited > MAX_ENTRIES {
                self.truncated = true;
                return;
            }
            let Ok(entry) = entry else {
                self.gap(path, Reason::Unreadable);
                continue;
            };
            match entry.file_type() {
                Ok(t) if t.is_dir() || t.is_symlink() => {
                    children.push(path.join(entry.file_name()))
                }
                Ok(_) => {}
                Err(_) => self.gap(path, Reason::Unreadable),
            }
        }
        children.sort();
        ancestors.insert(dir.clone());
        for child in children {
            if relative_name(&child).is_none() {
                self.gap(path, Reason::InvalidPath);
            } else {
                self.walk(&child, root, ancestors, depth + 1);
            }
            if self.truncated {
                break;
            }
        }
        ancestors.remove(&dir);
    }

    fn bundle(&mut self, root: &str, path: &Path, dir: &Path, depth: usize) {
        let md = dir.join("SKILL.md");
        let Some(source) = md
            .strip_prefix(&self.project.root)
            .ok()
            .and_then(relative_name)
        else {
            self.gap(path, Reason::InvalidPath);
            return;
        };
        if !self.skills.contains_key(&source) {
            if self.skills.len() >= MAX_BUNDLES {
                self.truncated = true;
                return;
            }
            let bytes = match read_small(&md, MAX_FILE) {
                Ok(bytes) => bytes,
                Err(e) => {
                    self.gap(
                        path,
                        if e.kind() == io::ErrorKind::InvalidData {
                            Reason::SizeLimit
                        } else {
                            Reason::Unreadable
                        },
                    );
                    return;
                }
            };
            if !valid_metadata(&bytes) {
                self.gap(path, Reason::InvalidMetadata);
                return;
            }
            let child = |name: &str| fs::symlink_metadata(dir.join(name)).is_ok_and(|m| m.is_dir());
            self.skills.insert(
                source.clone(),
                Skill {
                    content_id: self.project.workspace.content_id(&bytes),
                    resource: Resource::new(&self.project.workspace, source.clone(), &bytes),
                    has_scripts: child("scripts"),
                    has_assets: child("assets"),
                    has_references: child("references"),
                },
            );
        }
        let skill = self.skills.get_mut(&source).expect("bundle just inserted");
        for &runtime in &self.roots[root] {
            if runtime == Runtime::DeepseekHarness && depth > 1 {
                continue;
            }
            skill.resource.add_consumer(Consumer {
                runtime,
                path: relative_name(path).expect("checked before traversal"),
                shared: root == SHARED,
            });
        }
        if skill.resource.consumers.is_empty() {
            self.skills.remove(&source);
        }
    }
}

fn valid_metadata(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let Some(first) = lines.next() else {
        return true;
    };
    let Some(format) = first.trim_end().strip_prefix("---") else {
        return true;
    };
    let mut header = String::new();
    for line in lines {
        if line.trim_end() == "---" {
            if header.trim().is_empty() {
                return true;
            }
            return match format.trim().to_ascii_lowercase().as_str() {
                "" | "yaml" | "yml" => {
                    serde_yaml_ng::from_str::<serde_yaml_ng::Mapping>(&header).is_ok()
                }
                "json" => {
                    serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&header)
                        .is_ok()
                }
                _ => false,
            };
        }
        header.push_str(line);
        header.push('\n');
    }
    false
}
