//! Read-only settings. The catalog chooses explicit files, readers project
//! allowed declarations, and resolution describes file precedence only.
mod catalog;
mod reader;

use crate::{
    local::{LocalError, Project, now_ms},
    model::RevisionId,
    registry::Runtime,
    settings::{Layer, Status},
};
use catalog::{Field, Spec};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// Passed by the worker, never read from a project or request. Invalid
/// overrides surface as unreadable. They do not revert to a different home.
#[derive(Default)]
pub struct Roots {
    pub pi: Option<PathBuf>,
    pub copilot: Option<PathBuf>,
    pub dsh: Option<PathBuf>,
    pub cline: Option<PathBuf>,
    pub cline_data: Option<PathBuf>,
    pub hermes: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Value {
    True,
    False,
    Ask,
    Always,
    Never,
    Auto,
    Notify,
    Disable,
    Default,
    Plan,
    AcceptEdits,
    Strict,
    RequestReview,
    ProceedInSandbox,
    AlwaysProceed,
    #[serde(rename = "smart_approve")]
    SmartApprove,
    Smart,
    Manual,
    Off,
    Deny,
    Approve,
    Allow,
    Confirm,
    #[serde(rename = "always_allow_reading")]
    AlwaysAllowReading,
    V1,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Json,
    Jsonc,
    Yaml,
    Toml,
    Opaque,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// The scalar at the highest supported file level wins.
    Layered,
    /// The client ignores project declarations for this setting.
    User,
    /// A project value was found, but the client's use of it is unverified.
    UnverifiedProject,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub path: String,
    pub layer: Layer,
    pub priority: u8,
    pub status: Status,
    pub revision: Option<RevisionId>,
    pub values: BTreeMap<&'static str, Value>,
    /// Named collections only. A present key with unknown shape has no count.
    pub counts: BTreeMap<&'static str, Option<usize>>,
    pub extended_syntax: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub key: &'static str,
    pub scope: Scope,
    pub winner: Option<String>,
    pub value: Option<Value>,
    pub conflict: bool,
    pub incomplete: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Integration {
    pub runtime: Runtime,
    pub format: Format,
    pub sources: Vec<Source>,
    pub resolutions: Vec<Resolution>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub observed_at: u64,
    pub integrations: Vec<Integration>,
}

fn resolve(sources: &[Source], field: Field) -> Resolution {
    let mut result = Resolution {
        key: field.key,
        scope: field.scope,
        winner: None,
        value: None,
        conflict: false,
        incomplete: false,
    };
    let mut values = BTreeSet::new();
    for layer in sources.chunk_by(|a, b| a.priority == b.priority) {
        let project = layer[0].layer != Layer::User;
        if field.scope == Scope::User && project {
            continue;
        }
        let present: Vec<_> = layer
            .iter()
            .filter(|s| s.status != Status::Missing)
            .collect();
        let Some(first) = present.first() else {
            continue;
        };
        for source in &present {
            if let Some(&v) = source.values.get(field.key)
                && v != Value::Unsupported
            {
                values.insert(v);
            }
        }
        // Two sibling JSON/JSONC names represent one precedence level.
        // Without a tested tie-break, a lower winner cannot be established.
        let value = first.values.get(field.key).copied();
        if present.len() > 1
            || first.status != Status::Parsed
            || value == Some(Value::Unsupported)
            || (project && field.scope == Scope::UnverifiedProject && value.is_some())
        {
            result.incomplete = true;
            result.value = None;
            result.winner = None;
            continue;
        }
        if value.is_some() {
            result.winner = Some(first.path.clone());
            result.value = value;
        }
    }
    result.conflict = values.len() > 1;
    result
}

fn integration(project: &Project, spec: Spec) -> Integration {
    let sources: Vec<_> = spec
        .paths
        .iter()
        .map(|l| reader::inspect(project, &spec, l))
        .collect();
    let resolutions = spec.fields.iter().map(|f| resolve(&sources, *f)).collect();
    Integration {
        runtime: spec.runtime,
        format: spec.format,
        sources,
        resolutions,
    }
}

pub fn inspect(project: &Project, home: &Path, roots: &Roots) -> Result<Report, LocalError> {
    let integrations = catalog::list(project, home, roots)
        .into_iter()
        .map(|spec| integration(project, spec))
        .collect();
    Ok(Report {
        observed_at: now_ms()?,
        integrations,
    })
}
