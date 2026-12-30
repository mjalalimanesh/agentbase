//! Versioned integration IDs and independently declared capabilities.
//! The compatibility matrix includes operations still owned by SkillHub Local.

use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Runtime {
    ClaudeCode,
    Codex,
    Opencode,
    Pi,
    DeepseekHarness,
    Cursor,
    GeminiCli,
    GithubCopilot,
    Windsurf,
    Cline,
    Amp,
    Continue,
    Roo,
    Goose,
    Antigravity,
    HermesAgent,
    Zed,
    Warp,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub enum Family {
    Skills,
    Settings,
    #[serde(rename = "Settings sources")]
    SettingsSources,
    Hooks,
    #[serde(rename = "rules")]
    Rules,
    #[serde(rename = "memory")]
    Memory,
    #[serde(rename = "plugins")]
    Plugins,
    #[serde(rename = "MCP")]
    Mcp,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub enum Write {
    Copy,
    #[serde(rename = "Settings (Linux)")]
    Settings,
    #[serde(rename = "Hooks (Linux)")]
    Hooks,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Integration {
    pub id: Runtime,
    pub name: &'static str,
    pub project_roots: &'static [&'static str],
    pub read: &'static [Family],
    pub write: &'static [Write],
    pub live_mcp: bool,
    pub activity: bool,
    pub hook_activity: bool,
    pub trace: bool,
    pub security: bool,
}

pub const SHARED: &str = ".agents/skills";

const fn integration(
    id: Runtime,
    name: &'static str,
    project_roots: &'static [&'static str],
    read: &'static [Family],
    live_mcp: bool,
) -> Integration {
    Integration {
        id,
        name,
        project_roots,
        read,
        write: match id {
            Runtime::Codex => &[Write::Copy, Write::Settings],
            Runtime::ClaudeCode => &[Write::Copy, Write::Settings, Write::Hooks],
            _ => &[Write::Copy],
        },
        live_mcp,
        activity: matches!(id, Runtime::Codex | Runtime::ClaudeCode),
        hook_activity: matches!(id, Runtime::ClaudeCode),
        trace: matches!(id, Runtime::Codex | Runtime::ClaudeCode),
        security: matches!(id, Runtime::Codex | Runtime::ClaudeCode),
    }
}

use Family::*;
use Runtime::*;

#[rustfmt::skip]
pub static REGISTRY: &[Integration] = &[
    integration(ClaudeCode, "Claude Code", &[".claude/skills"], &[Skills, Rules, Memory, Plugins, Mcp, Settings, Hooks], true),
    integration(Codex, "Codex", &[SHARED], &[Skills, Memory, Plugins, Mcp, Settings, Hooks], true),
    integration(Opencode, "OpenCode", &[SHARED], &[Skills, Plugins, Mcp, Settings], true),
    integration(Pi, "Pi", &[".pi/skills", SHARED], &[Skills, Rules, Mcp, Settings], true),
    integration(DeepseekHarness, "DeepSeek Harness", &[".dsh/skills", SHARED], &[Skills, Rules, SettingsSources], false),
    integration(Cursor, "Cursor", &[SHARED], &[Skills, Rules, Plugins, Mcp, SettingsSources], true),
    integration(GeminiCli, "Gemini CLI", &[SHARED], &[Skills, Rules, Memory, Plugins, Mcp, Settings], true),
    integration(GithubCopilot, "GitHub Copilot", &[SHARED], &[Skills, Rules, Mcp, Settings], true),
    integration(Windsurf, "Windsurf", &[".windsurf/skills"], &[Skills, Rules, Memory, Mcp, SettingsSources], true),
    integration(Cline, "Cline", &[SHARED], &[Skills, Rules, Memory, Mcp, SettingsSources], true),
    integration(Amp, "Amp", &[SHARED], &[Skills, Settings], false),
    integration(Continue, "Continue", &[".continue/skills"], &[Skills, Mcp, Settings], true),
    integration(Roo, "Roo Code", &[".roo/skills"], &[Skills, SettingsSources], false),
    integration(Goose, "Goose", &[".goose/skills"], &[Skills, Settings], false),
    integration(Antigravity, "Antigravity", &[SHARED], &[Skills, Settings], false),
    integration(HermesAgent, "Hermes Agent", &[".hermes/skills"], &[Skills, Settings], false),
    integration(Zed, "Zed", &[SHARED], &[Skills, Mcp, Settings], true),
    integration(Warp, "Warp", &[SHARED], &[Skills, Settings], false),
];

impl Runtime {
    pub fn integration(self) -> &'static Integration {
        REGISTRY
            .iter()
            .find(|r| r.id == self)
            .expect("runtime missing from registry")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn capability_claims_are_independent() {
        let ids = REGISTRY.iter().map(|r| r.id).collect::<BTreeSet<_>>();
        assert_eq!(ids.len(), 18);
        assert_eq!(ids.len(), REGISTRY.len());
        assert_eq!(REGISTRY.iter().filter(|r| r.live_mcp).count(), 11);
        assert_eq!(REGISTRY.iter().filter(|r| r.security).count(), 2);
        assert_eq!(REGISTRY.iter().filter(|r| r.activity).count(), 2);
        assert_eq!(REGISTRY.iter().filter(|r| r.trace).count(), 2);
        // A future parser can read a declaration without supporting any write or probe.
        let read_only = Integration {
            write: &[],
            ..integration(Pi, "Test", &[SHARED], &[Mcp], false)
        };
        assert!(read_only.read.contains(&Mcp));
        assert!(!read_only.live_mcp && read_only.write.is_empty());
    }
}
