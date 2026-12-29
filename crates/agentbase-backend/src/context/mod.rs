//! Read-only resource provenance. Lock declarations and reviewer pins are
//! independent references. Neither demonstrates execution or publisher trust.
mod digest;
pub mod documents;
mod metadata;
pub mod pins;

use crate::{
    codex, health, inventory,
    local::{LocalError, Project, now_ms},
    model::{DigestId, ResourceId, Workspace},
    registry::Runtime,
    settings::{Layer, Status},
};
use digest::{Budget, children};
use documents::Document;
use pins::Pin;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::ErrorKind,
    path::{Path, PathBuf},
};

const LIMIT: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Integrity {
    Missing,
    Matched,
    Mismatch,
    Unverified,
}

impl Integrity {
    fn check(expected: Option<&DigestId>, observed: Option<&DigestId>) -> Self {
        match (expected, observed) {
            (None, _) => Self::Missing,
            (Some(_), None) => Self::Unverified,
            (Some(a), Some(b)) if a == b => Self::Matched,
            _ => Self::Mismatch,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    Missing,
    Local,
    Git,
    Registry,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DependencyKind {
    Package,
    Plugin,
    Mcp,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    pub kind: DependencyKind,
    pub name: String,
    pub revision: Option<String>,
    pub declared: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BundleKind {
    Skill,
    Plugin,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    pub id: ResourceId,
    pub path: String,
    pub family: BundleKind,
    pub layer: Layer,
    pub consumers: BTreeSet<Runtime>,
    pub digest: Option<DigestId>,
    pub files: Option<usize>,
    pub origin: Origin,
    pub origin_id: Option<ResourceId>,
    pub repository: Option<String>,
    pub commit: Option<String>,
    pub version: Option<String>,
    pub manifests: Vec<&'static str>,
    pub lock_digest: Option<DigestId>,
    pub lock_integrity: Integrity,
    pub dependencies: Vec<Dependency>,
    pub partial: bool,
    pub pin: Option<Pin>,
    pub integrity: Integrity,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub workspace: Workspace,
    pub observed_at: u64,
    pub documents: Vec<Document>,
    pub bundles: Vec<Bundle>,
    pub gaps: usize,
    pub lock_status: Status,
    pub orphan_pins: BTreeMap<ResourceId, Pin>,
    pub pin_supported: bool,
}

struct Candidate {
    id: ResourceId,
    path: String,
    root: PathBuf,
    family: BundleKind,
    layer: Layer,
    consumers: BTreeSet<Runtime>,
}

struct Discovery<'a> {
    project: &'a Project,
    candidates: Vec<Candidate>,
    gaps: usize,
    directories: usize,
}

impl Discovery<'_> {
    fn plugins(&mut self, base: &Path, label: &str, depth: usize, runtime: Option<Runtime>) {
        if self.directories >= 1024 || self.candidates.len() >= LIMIT {
            self.gaps += 1;
            return;
        }
        self.directories += 1;
        let entries = match children(base, 128) {
            Ok(v) => v,
            Err(e) if e.kind() == ErrorKind::NotFound => return,
            Err(_) => {
                self.gaps += 1;
                return;
            }
        };
        for (name, kind) in entries {
            if kind.is_symlink() {
                self.gaps += 1;
                continue;
            }
            if !kind.is_dir() || name.starts_with('.') {
                continue;
            }
            if self.candidates.len() >= LIMIT {
                self.gaps += 1;
                break;
            }
            let root = base.join(&name);
            let path = format!("{label}/{name}");
            if depth > 1 {
                self.plugins(&root, &path, depth - 1, runtime);
                continue;
            }
            let mut consumers = BTreeSet::new();
            let layer = if let Some(runtime) = runtime {
                // A marketplace directory may also contain docs or tooling.
                if ![
                    ".claude-plugin/plugin.json",
                    ".codex-plugin/plugin.json",
                    "plugin.json",
                    "package.json",
                    "skills",
                ]
                .iter()
                .any(|name| {
                    std::fs::symlink_metadata(root.join(name)).is_ok_and(|m| {
                        if *name == "skills" {
                            m.is_dir()
                        } else {
                            m.is_file()
                        }
                    })
                }) {
                    continue;
                }
                consumers.insert(runtime);
                Layer::User
            } else {
                let mut found = false;
                for (file, consumer) in [
                    (".claude-plugin/plugin.json", Some(Runtime::ClaudeCode)),
                    (".codex-plugin/plugin.json", Some(Runtime::Codex)),
                    ("plugin.json", None),
                ] {
                    match std::fs::symlink_metadata(root.join(file)) {
                        Ok(m) if m.is_file() => {
                            found = true;
                            consumers.extend(consumer);
                        }
                        Err(e) if e.kind() == ErrorKind::NotFound => {}
                        _ => self.gaps += 1,
                    }
                }
                if !found {
                    continue;
                }
                Layer::Project
            };
            self.candidates.push(Candidate {
                id: self
                    .project
                    .workspace
                    .resource(&format!("plugin/v1/{path}")),
                family: BundleKind::Plugin,
                path,
                root,
                layer,
                consumers,
            });
        }
    }
}

pub fn inspect(
    project: &Project,
    home: &Path,
    mut pins: BTreeMap<ResourceId, Pin>,
) -> Result<Report, LocalError> {
    let (documents, gaps) = documents::inspect(project, home);
    let inventory = inventory::scan(project)?;
    let mut discovery = Discovery {
        project,
        candidates: vec![],
        directories: 0,
        gaps: gaps + inventory.gaps.len() + usize::from(inventory.truncated),
    };
    for skill in inventory.skills {
        if discovery.candidates.len() >= LIMIT {
            discovery.gaps += 1;
            break;
        }
        let Some(path) = skill.resource.source.strip_suffix("/SKILL.md") else {
            discovery.gaps += 1;
            continue;
        };
        discovery.candidates.push(Candidate {
            id: skill.resource.id,
            path: path.to_owned(),
            root: project.root.join(path),
            family: BundleKind::Skill,
            layer: Layer::Project,
            consumers: skill
                .resource
                .consumers
                .into_iter()
                .map(|c| c.runtime)
                .collect(),
        });
    }
    discovery.plugins(&project.root.join("plugins"), "plugins", 1, None);
    let codex_label = if project.codex_home.is_some() {
        "$CODEX_HOME/plugins/cache"
    } else {
        "~/.codex/plugins/cache"
    };
    discovery.plugins(
        &codex::user_root(project, home).join("plugins/cache"),
        codex_label,
        3,
        Some(Runtime::Codex),
    );
    for (relative, depth, runtime) in [
        (".claude/plugins/cache", 3, Runtime::ClaudeCode),
        (".claude/plugins/marketplaces", 2, Runtime::ClaudeCode),
        (".cursor/plugins/cache", 3, Runtime::Cursor),
        (".config/opencode/plugins/cache", 2, Runtime::Opencode),
        (".gemini/plugins/cache", 2, Runtime::GeminiCli),
    ] {
        discovery.plugins(
            &home.join(relative),
            &format!("~/{relative}"),
            depth,
            Some(runtime),
        );
    }
    let servers = health::mcp::inspect(project, home)
        .into_iter()
        .filter(|s| s.runtime == Runtime::Codex)
        .flat_map(|s| s.servers)
        .filter(|s| !s.disabled && !s.invalid)
        .map(|s| s.id)
        .collect();
    let (lock, lock_status) = match metadata::json(&project.root.join("skills-lock.json")) {
        Ok(value) if value["skills"].is_object() => {
            let status = if value["version"] == 2 {
                Status::Parsed
            } else {
                Status::Ambiguous
            };
            (Some(value), status)
        }
        Ok(_) => (None, Status::Invalid),
        Err(status) => (None, status),
    };
    let mut budget = Budget::default();
    let mut bundles = vec![];
    for item in discovery.candidates {
        let observed = digest::compute(&item.root, &mut budget).filter(|d| d.files > 0);
        let digest = observed.as_ref().map(|d| d.exact.clone());
        let pin = pins.remove(&item.id);
        let integrity = Integrity::check(pin.as_ref().map(|p| &p.digest), digest.as_ref());
        let mut bundle = Bundle {
            id: item.id,
            path: item.path,
            family: item.family,
            layer: item.layer,
            consumers: item.consumers,
            digest,
            files: observed.as_ref().map(|d| d.files),
            origin: Origin::Missing,
            origin_id: None,
            repository: None,
            commit: None,
            version: None,
            manifests: vec![],
            lock_digest: None,
            lock_integrity: Integrity::Missing,
            dependencies: vec![],
            partial: observed.is_none(),
            pin,
            integrity,
        };
        if let Some(lock) = &lock {
            bundle.lock(project, lock, observed.as_ref().map(|d| &d.skills_v2));
        }
        bundle.manifests(project, &item.root, &servers);
        if bundle.family == BundleKind::Plugin && bundle.manifests.is_empty() {
            bundle.partial = true;
        }
        bundles.push(bundle);
    }
    Ok(Report {
        workspace: project.workspace.clone(),
        observed_at: now_ms()?,
        documents,
        bundles,
        gaps: discovery.gaps,
        lock_status,
        orphan_pins: pins,
        pin_supported: cfg!(unix),
    })
}

#[cfg(test)]
mod tests;
