//! File-based comparison summaries. Each workspace is projected separately.
//! Counts do not identify matching permissions, installed tools or runtime use.
use super::{incomplete, mcp};
use crate::{
    codex, hooks,
    registry::Runtime,
    settings::{self, Layer, Policy, Status, ToolClass},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    /// Successfully parsed layers, including a file with zero declarations.
    pub layers: BTreeSet<Layer>,
    pub partial: bool,
}

impl Coverage {
    fn observe(&mut self, layer: Layer, status: Status) -> bool {
        self.partial |= incomplete(status);
        if status == Status::Parsed {
            self.layers.insert(layer);
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Servers {
    pub coverage: Coverage,
    pub declarations: usize,
    pub disabled: usize,
    pub overlapping: usize,
    pub authentication: BTreeSet<mcp::Auth>,
    pub allowed_lists: usize,
    pub denied_lists: usize,
    pub allowed_entries: usize,
    pub denied_entries: usize,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Handlers {
    pub coverage: Coverage,
    pub declarations: usize,
    pub commands: usize,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub settings: Coverage,
    pub rules: BTreeMap<ToolClass, BTreeMap<Policy, usize>>,
    pub mcp: Servers,
    pub hooks: Handlers,
}

/// Use the same observations as Health. Never mix projections from subsequent
/// reads or treat unparsed fragments as complete evidence for a layer.
pub(super) fn summaries(
    claude: &settings::SettingsReport,
    codex: &codex::Report,
    hooks: &hooks::Report,
    mcp: &[mcp::Source],
) -> BTreeMap<Runtime, Summary> {
    let mut claude_access = Summary::default();
    for file in &claude.sources {
        if claude_access.settings.observe(file.layer, file.status) {
            for rule in &file.rules {
                *claude_access
                    .rules
                    .entry(rule.tool)
                    .or_default()
                    .entry(rule.policy)
                    .or_default() += 1;
            }
        }
    }
    let mut codex_access = Summary::default();
    for file in &codex.sources {
        codex_access.settings.observe(file.layer, file.status);
        codex_access.settings.partial |= file.has_profiles;
        codex_access.hooks.coverage.partial |= file.inline_hooks || incomplete(file.status);
    }
    for (runtime, summary) in [
        (Runtime::ClaudeCode, &mut claude_access),
        (Runtime::Codex, &mut codex_access),
    ] {
        let handlers = &mut summary.hooks;
        for file in hooks.sources.iter().filter(|s| s.runtime == runtime) {
            if handlers.coverage.observe(file.layer, file.status) {
                handlers.coverage.partial |= file.truncated || file.gaps > 0;
                for hook in &file.hooks {
                    handlers.declarations += 1;
                    handlers.commands += usize::from(hook.handler == hooks::Handler::Command);
                    handlers.coverage.partial |= hook.unrecognized;
                }
            }
        }
        let servers = &mut summary.mcp;
        for file in mcp.iter().filter(|s| s.runtime == runtime) {
            if servers.coverage.observe(file.layer, file.status) {
                servers.coverage.partial |= file.truncated;
                for server in &file.servers {
                    servers.declarations += 1;
                    servers.coverage.partial |= server.invalid;
                    servers.disabled += usize::from(server.disabled);
                    servers.overlapping += usize::from(server.overlapping);
                    servers.authentication.extend(&server.authentication);
                    if let Some(n) = server.allowed_tools {
                        servers.allowed_lists += 1;
                        servers.allowed_entries += n;
                    }
                    if let Some(n) = server.denied_tools {
                        servers.denied_lists += 1;
                        servers.denied_entries += n;
                    }
                }
            }
        }
    }
    BTreeMap::from([
        (Runtime::ClaudeCode, claude_access),
        (Runtime::Codex, codex_access),
    ])
}
