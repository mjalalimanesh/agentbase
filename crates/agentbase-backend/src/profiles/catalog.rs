//! Translate local observations to explicit mapping candidates. Labels here
//! never enter manifests, assignment history or exports.
use super::{Error, manifest::Family};
use crate::{
    codex,
    context::{self, documents},
    health::{self, credentials},
    hooks::{self, TargetStatus},
    local::{Project, now_ms, read_small},
    model::{DigestId, ResourceId},
    registry::Runtime,
    settings::{self, Layer, Status},
};
use serde::Serialize;
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub family: Family,
    pub reference: ResourceId,
    pub revision: DigestId,
    pub path: String,
    pub layer: Layer,
    pub agents: BTreeSet<Runtime>,
    pub executable: bool,
    pub missing: usize,
    pub unverified: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub observed_at: u64,
    pub candidates: Vec<Candidate>,
    pub claude: settings::SettingsReport,
    pub codex: codex::Report,
    pub gaps: usize,
}

pub fn scan(home: &Path, project: &Project) -> Result<Catalog, Error> {
    let context = context::inspect(project, home, Default::default())?;
    let mut result = Catalog {
        candidates: vec![],
        observed_at: now_ms()?,
        gaps: context.gaps,
        claude: settings::inspect(project, home)?,
        codex: codex::inspect(project, home)?,
    };
    for bundle in context.bundles {
        let Some(revision) = bundle.digest else {
            result.gaps += 1;
            continue;
        };
        if bundle.consumers.is_empty() || credentials::detected(&bundle.path) {
            result.gaps += 1;
            continue;
        }
        let missing = bundle
            .dependencies
            .iter()
            .filter(|d| d.declared == Some(false))
            .count();
        let unverified = bundle
            .dependencies
            .iter()
            .filter(|d| d.declared.is_none())
            .count()
            + usize::from(bundle.partial);
        result.candidates.push(Candidate {
            family: match bundle.family {
                context::BundleKind::Plugin => Family::Plugin,
                context::BundleKind::Skill => Family::Skill,
            },
            reference: bundle.id,
            revision,
            path: bundle.path,
            agents: bundle.consumers,
            layer: bundle.layer,
            executable: true,
            missing,
            unverified,
        });
    }
    for doc in context.documents {
        if doc.family == documents::Family::Memory
            || doc.layer == Layer::User
            || doc.status == Status::Missing
        {
            continue;
        }
        if !matches!(
            doc.selection,
            documents::Selection::Preferred | documents::Selection::Candidate
        ) || credentials::detected(&doc.path)
        {
            result.gaps += 1;
            continue;
        }
        let Ok(bytes) = read_small(&project.root.join(&doc.path), settings::MAX_SETTINGS) else {
            result.gaps += 1;
            continue;
        };
        if doc.revision != Some(doc.id.revision(&bytes))
            || !std::str::from_utf8(&bytes).is_ok_and(|text| !credentials::detected(text))
        {
            result.gaps += 1;
            continue;
        }
        result.candidates.push(Candidate {
            family: Family::Instruction,
            reference: doc.id,
            revision: DigestId::derive(&[b"instruction/v1", &bytes]),
            path: doc.path,
            layer: doc.layer,
            agents: BTreeSet::from([doc.runtime]),
            executable: false,
            missing: 0,
            unverified: 0,
        });
    }
    for source in hooks::inspect(project, home)?.sources {
        result.gaps += source.gaps + usize::from(source.truncated);
        for hook in source.hooks {
            let Some(script) = hook
                .script
                .filter(|_| !hook.unrecognized && !source.credential && !hook.conditional)
            else {
                result.gaps += 1;
                continue;
            };
            let Ok(bytes) = read_small(&project.root.join(&script.path), 1024 * 1024) else {
                result.gaps += 1;
                continue;
            };
            if script.revision != Some(project.workspace.resource(&script.path).revision(&bytes)) {
                result.gaps += 1;
                continue;
            }
            result.candidates.push(Candidate {
                family: Family::Hook,
                reference: hook.id,
                revision: DigestId::derive(&[
                    b"hook-and-script/v1",
                    hook.declaration.as_str().as_bytes(),
                    &bytes,
                ]),
                path: format!(
                    "{} · {:?} · {} {}",
                    source.path,
                    hook.trigger,
                    script.interpreter.name(),
                    script.path
                ),
                layer: source.layer,
                agents: BTreeSet::from([source.runtime]),
                executable: true,
                missing: 0,
                unverified: 0,
            });
        }
    }
    for source in health::mcp::inspect(project, home) {
        result.gaps += usize::from(source.truncated);
        for server in source.servers {
            if server.invalid || server.credential || server.disabled {
                result.gaps += 1;
                continue;
            }
            result.candidates.push(Candidate {
                family: Family::Mcp,
                reference: project.workspace.resource(&format!(
                    "mcp-binding/v1/{}/{}",
                    source.path,
                    server.id.as_str()
                )),
                revision: server.declaration,
                path: format!(
                    "{} · #{:.10} · {:?}",
                    source.path,
                    server.id.as_str(),
                    server.transport
                ),
                layer: source.layer,
                agents: BTreeSet::from([source.runtime]),
                executable: true,
                missing: usize::from(matches!(
                    server.dependency,
                    Some(TargetStatus::Missing | TargetStatus::Unreadable)
                )),
                unverified: usize::from(server.overlapping),
            });
        }
    }
    result.gaps += result.candidates.len().saturating_sub(512);
    result.candidates.truncate(512);
    Ok(result)
}
