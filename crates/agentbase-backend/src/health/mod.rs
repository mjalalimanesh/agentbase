//! Inspect local configuration without interpreting file contents as activity.
//! Only fixed source labels, enums, counts and scoped identifiers cross this boundary.
pub(crate) mod credentials;
pub mod mcp;

use crate::local::{LocalError, Project, now_ms, read_small};
use crate::model::{ResourceId, RevisionId};
use crate::registry::Runtime;
use crate::settings::{Layer, Policy, Status};
use crate::{codex, hooks, inventory, settings};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Check {
    Credential,
    Cleartext,
    MalformedServer,
    OverlappingName,
    MissingDependency,
    UnreadableDependency,
    PermissionConflict,
    WideAllow,
    UnrestrictedSandbox,
    MixedModels,
    DuplicateSkill,
    BrokenLink,
    PossibleInstructionConflict,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Family {
    Hooks,
    Mcp,
    Skills,
    Settings,
    Instructions,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub check: Check,
    pub severity: Severity,
    pub hypothesis: bool,
    pub runtime: Option<Runtime>,
    pub layer: Layer,
    pub family: Family,
    pub source: &'static str,
    pub reference: ResourceId,
    pub revision: Option<RevisionId>,
    pub related: Option<ResourceId>,
}

/// Metadata suitable for project history. No file labels, names or free text.
/// An observation describes a declaration, never a confirmed effective grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Issue {
    pub check: Check,
    pub severity: Severity,
    pub hypothesis: bool,
    pub runtime: Option<Runtime>,
    pub layer: Layer,
    pub family: Family,
    pub reference: ResourceId,
    pub revision: Option<RevisionId>,
    pub related: Option<ResourceId>,
}
impl From<&Finding> for Issue {
    fn from(f: &Finding) -> Self {
        Self {
            check: f.check,
            severity: f.severity,
            hypothesis: f.hypothesis,
            runtime: f.runtime,
            layer: f.layer,
            family: f.family,
            reference: f.reference.clone(),
            revision: f.revision.clone(),
            related: f.related.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    #[serde(skip)]
    pub(crate) workspace: crate::model::Workspace,
    pub observed_at: u64,
    pub findings: Vec<Finding>,
    pub incomplete: bool,
    pub truncated: bool,
    pub mcp: Vec<mcp::Source>,
    pub claude: settings::SettingsReport,
    pub codex: codex::Report,
    pub hooks: Vec<HookCount>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookCount {
    pub runtime: Runtime,
    pub path: &'static str,
    pub layer: Layer,
    pub status: Status,
    pub handlers: usize,
    pub commands: usize,
    pub gaps: usize,
}

impl From<&hooks::Source> for HookCount {
    fn from(s: &hooks::Source) -> Self {
        Self {
            runtime: s.runtime,
            path: s.path,
            layer: s.layer,
            status: s.status,
            handlers: s.hooks.len(),
            commands: s
                .hooks
                .iter()
                .filter(|h| h.handler == hooks::Handler::Command)
                .count(),
            gaps: s.gaps + s.hooks.iter().filter(|h| h.unrecognized).count(),
        }
    }
}

#[derive(Clone, Copy)]
struct Location {
    runtime: Option<Runtime>,
    family: Family,
    layer: Layer,
    source: &'static str,
}
impl Location {
    fn issue(self, check: Check, reference: &ResourceId, revision: Option<&RevisionId>) -> Finding {
        use Check::*;
        Finding {
            check,
            severity: match check {
                Credential | Cleartext | UnrestrictedSandbox => Severity::High,
                DuplicateSkill | OverlappingName | PossibleInstructionConflict => Severity::Low,
                _ => Severity::Medium,
            },
            hypothesis: matches!(check, Credential | PossibleInstructionConflict),
            runtime: self.runtime,
            family: self.family,
            layer: self.layer,
            source: self.source,
            reference: reference.clone(),
            revision: revision.cloned(),
            related: None,
        }
    }
}

fn dependency(status: Option<hooks::TargetStatus>) -> Option<Check> {
    match status {
        Some(hooks::TargetStatus::Missing) => Some(Check::MissingDependency),
        Some(hooks::TargetStatus::Unreadable) => Some(Check::UnreadableDependency),
        _ => None,
    }
}
fn incomplete(status: Status) -> bool {
    !matches!(status, Status::Parsed | Status::Missing)
}

fn instructions(project: &Project, out: &mut Vec<Finding>) -> bool {
    // Strict literal "always ..." / "never ..." pairs only. Ignore command
    // examples in simple fenced blocks. The text never leaves this function.
    let mut seen = BTreeMap::new();
    let mut gap = false;
    for (runtime, source) in [
        (Runtime::ClaudeCode, "CLAUDE.md"),
        (Runtime::ClaudeCode, ".claude/CLAUDE.md"),
        (Runtime::ClaudeCode, "CLAUDE.local.md"),
        (Runtime::Codex, "AGENTS.md"),
        (Runtime::Codex, "AGENTS.override.md"),
    ] {
        let bytes = match read_small(&project.root.join(source), settings::MAX_SETTINGS) {
            Ok(b) => b,
            Err(e) => {
                gap |= e.kind() != std::io::ErrorKind::NotFound;
                continue;
            }
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            gap = true;
            continue;
        };
        let id = project.workspace.resource(source);
        let rev = id.revision(&bytes);
        let loc = Location {
            runtime: Some(runtime),
            source,
            layer: if source == "CLAUDE.local.md" {
                Layer::Local
            } else {
                Layer::Project
            },
            family: Family::Instructions,
        };
        if credentials::detected(text) {
            out.push(loc.issue(Check::Credential, &id, Some(&rev)));
        }
        let mut fenced = false;
        let mut reported = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with("\x60\x60\x60") || line.starts_with("~~~") {
                fenced = !fenced;
                continue;
            }
            if fenced || line.len() > 240 {
                continue;
            }
            let normalized = line
                .trim_start_matches(['-', '*', ' '])
                .trim_end_matches(['.', '!'])
                .to_ascii_lowercase();
            let Some((prefix, action)) = normalized.split_once(' ') else {
                continue;
            };
            if !matches!(prefix, "always" | "never") || action.trim().is_empty() {
                continue;
            }
            let key = (
                runtime,
                project.workspace.content_id(action.trim().as_bytes()),
            );
            if let Some((verb, prior)) = seen.get(&key) {
                if *verb != prefix && !reported {
                    let mut issue = loc.issue(Check::PossibleInstructionConflict, &id, Some(&rev));
                    issue.related = Some(ResourceId::clone(prior));
                    out.push(issue);
                    reported = true;
                }
            } else {
                seen.insert(key, (prefix.to_owned(), id.clone()));
            }
        }
    }
    gap
}

pub fn inspect(project: &Project, home: &Path) -> Result<Report, LocalError> {
    let inventory = inventory::scan(project)?;
    let claude = settings::inspect(project, home)?;
    let codex = codex::inspect(project, home)?;
    let hooks = hooks::inspect(project, home)?;
    let mcp = mcp::inspect(project, home);
    let (findings, incomplete, truncated) =
        evaluate(project, &inventory, &claude, &codex, &hooks, &mcp, true);
    Ok(Report {
        workspace: project.workspace.clone(),
        observed_at: now_ms()?,
        findings,
        incomplete,
        truncated,
        mcp,
        claude,
        codex,
        hooks: hooks.sources.iter().map(HookCount::from).collect(),
    })
}

// Use the observations already collected for a snapshot. In particular,
// don't re-read a settings file to attach findings to its earlier revision.
pub(crate) fn evaluate(
    project: &Project,
    inventory: &inventory::Inventory,
    claude: &settings::SettingsReport,
    codex: &codex::Report,
    hooks: &hooks::Report,
    mcp: &[mcp::Source],
    include_user: bool,
) -> (Vec<Finding>, bool, bool) {
    use Check::*;
    let include = |layer| include_user || layer != Layer::User;
    let mut out = vec![];
    let mut partial = inventory.truncated || !inventory.gaps.is_empty();
    partial |= instructions(project, &mut out);
    let mut skills = BTreeMap::new();
    let loc = Location {
        runtime: None,
        family: Family::Skills,
        layer: Layer::Project,
        source: "SKILL.md",
    };
    for skill in &inventory.skills {
        let r = &skill.resource;
        if let Some(first) = skills.get(&skill.content_id) {
            let mut issue = loc.issue(DuplicateSkill, &r.id, Some(&r.revision));
            issue.related = Some(ResourceId::clone(first));
            out.push(issue);
        } else {
            skills.insert(&skill.content_id, r.id.clone());
        }
    }
    for gap in &inventory.gaps {
        if gap.reason == inventory::Reason::BrokenLink {
            out.push(loc.issue(BrokenLink, &project.workspace.resource(&gap.path), None));
        }
    }
    let mut rules = BTreeMap::<_, BTreeSet<Policy>>::new();
    for s in claude.sources.iter().filter(|s| include(s.layer)) {
        let loc = Location {
            runtime: Some(Runtime::ClaudeCode),
            source: s.path,
            layer: s.layer,
            family: Family::Settings,
        };
        partial |= incomplete(s.status);
        if s.credential {
            out.push(loc.issue(
                Credential,
                &project.workspace.resource(s.path),
                s.revision.as_ref(),
            ));
        }
        for rule in &s.rules {
            let prior = rules.entry(&rule.id).or_default();
            if prior.insert(rule.policy) && prior.len() > 1 {
                out.push(loc.issue(PermissionConflict, &rule.id, s.revision.as_ref()));
            }
            if rule.policy == Policy::Allow && rule.broad {
                out.push(loc.issue(WideAllow, &rule.id, s.revision.as_ref()));
            }
        }
    }
    for s in codex.sources.iter().filter(|s| include(s.layer)) {
        let loc = Location {
            runtime: Some(Runtime::Codex),
            source: s.path,
            layer: s.layer,
            family: Family::Settings,
        };
        partial |= incomplete(s.status) || s.inline_hooks || s.has_profiles;
        let id = project.workspace.resource(s.path);
        if s.credential {
            out.push(loc.issue(Credential, &id, s.revision.as_ref()));
        }
        if s.values
            .values()
            .any(|v| *v == codex::Value::DangerFullAccess)
        {
            out.push(loc.issue(UnrestrictedSandbox, &id, s.revision.as_ref()));
        }
        if include_user
            && codex.mixed_permissions
            && s.layer == Layer::Project
            && s.status == Status::Parsed
        {
            out.push(loc.issue(MixedModels, &id, s.revision.as_ref()));
        }
    }
    partial |= include_user && codex.resolutions.iter().any(|r| r.incomplete);
    for s in hooks.sources.iter().filter(|s| include(s.layer)) {
        let loc = Location {
            runtime: Some(s.runtime),
            family: Family::Hooks,
            layer: s.layer,
            source: s.path,
        };
        partial |= incomplete(s.status) || s.truncated || s.gaps != 0;
        if s.runtime == Runtime::Codex && s.credential {
            out.push(loc.issue(
                Credential,
                &project.workspace.resource(s.path),
                s.revision.as_ref(),
            ));
        }
        for h in &s.hooks {
            partial |= h.unrecognized;
            if !h.custom_directory
                && let Some(check) = dependency(h.script.as_ref().map(|s| s.status))
            {
                out.push(loc.issue(check, &h.id, Some(&h.revision)));
            }
        }
    }
    for s in mcp.iter().filter(|s| include(s.layer)) {
        let loc = Location {
            runtime: Some(s.runtime),
            family: Family::Mcp,
            layer: s.layer,
            source: s.path,
        };
        partial |= incomplete(s.status) || s.truncated;
        for server in &s.servers {
            for check in [
                server.credential.then_some(Credential),
                (server.transport == mcp::Transport::Cleartext).then_some(Cleartext),
                server.invalid.then_some(MalformedServer),
                (include_user && server.overlapping).then_some(OverlappingName),
                dependency(server.dependency),
            ]
            .into_iter()
            .flatten()
            {
                out.push(loc.issue(check, &server.id, Some(&server.revision)));
            }
            partial |= server.invalid;
        }
    }
    out.sort_by_key(|v| (v.severity, v.check));
    let truncated = out.len() > 300;
    out.truncate(300);
    (out, partial || truncated, truncated)
}
