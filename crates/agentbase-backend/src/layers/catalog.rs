//! File locations for one local workspace root. No ancestor traversal,
//! includes, provider files or profile discovery.
use super::{Format, Layer, Path, PathBuf, Project, Roots, Runtime, Scope};

#[derive(Clone, Copy)]
pub(super) struct Field {
    pub key: &'static str,
    pub scope: Scope,
}
const fn setting(key: &'static str) -> Field {
    Field {
        key,
        scope: Scope::Layered,
    }
}
const fn user(key: &'static str) -> Field {
    Field {
        key,
        scope: Scope::User,
    }
}
const fn uncertain(key: &'static str) -> Field {
    Field {
        key,
        scope: Scope::UnverifiedProject,
    }
}

pub(super) struct Spec {
    pub runtime: Runtime,
    pub format: Format,
    pub fields: Vec<Field>,
    pub paths: Vec<Location>,
}

pub(super) struct Location {
    pub path: String,
    pub file: PathBuf,
    pub layer: Layer,
    pub priority: u8,
}

impl Location {
    fn project(project: &Project, path: &str, priority: u8) -> Self {
        Self {
            path: path.to_owned(),
            file: project.root.join(path),
            layer: Layer::Project,
            priority,
        }
    }
    fn user(home: &Path, path: &str) -> Self {
        Self {
            path: format!("~/{path}"),
            file: home.join(path),
            layer: Layer::User,
            priority: 0,
        }
    }
    fn alternate(base: &Path, name: &str, path: &str) -> Self {
        Self {
            path: format!("${name}/{path}"),
            file: base.join(path),
            layer: Layer::User,
            priority: 0,
        }
    }
}

pub(super) fn list(project: &Project, home: &Path, roots: &Roots) -> Vec<Spec> {
    use Format::*;
    use Runtime::*;
    let global = |path: &str| Location::user(home, path);
    let shared = |path: &str| Location::project(project, path, 1);
    let configured = |base: &Option<PathBuf>, name: &str, fallback: &str, path: &str| match base {
        Some(dir) => Location::alternate(dir, name, path),
        None => global(&format!("{fallback}/{path}")),
    };
    let mut opencode = Vec::new();
    for level in 0..3 {
        for name in ["opencode.json", "opencode.jsonc"] {
            opencode.push(match level {
                0 => global(&format!(".config/opencode/{name}")),
                1 => shared(name),
                _ => Location::project(project, &format!(".opencode/{name}"), 2),
            });
        }
    }
    let cline = match &roots.cline_data {
        Some(dir) => Location::alternate(dir, "CLINE_DATA_DIR", "settings/global-settings.json"),
        None => configured(
            &roots.cline,
            "CLINE_DIR",
            ".cline",
            "data/settings/global-settings.json",
        ),
    };
    let repo_local = Location {
        layer: Layer::Local,
        ..Location::project(project, ".github/copilot/settings.local.json", 2)
    };
    vec![
        Spec {
            runtime: Opencode,
            format: Jsonc,
            fields: vec![
                user("update"),
                setting("snapshots"),
                setting("compaction.auto"),
            ],
            paths: opencode,
        },
        Spec {
            runtime: Pi,
            format: Json,
            fields: vec![
                user("defaultProjectTrust"),
                setting("compaction.enabled"),
                setting("hideThinkingBlock"),
            ],
            paths: vec![
                configured(
                    &roots.pi,
                    "PI_CODING_AGENT_DIR",
                    ".pi/agent",
                    "settings.json",
                ),
                shared(".pi/settings.json"),
            ],
        },
        Spec {
            runtime: GeminiCli,
            format: Json,
            fields: vec![
                setting("tools.sandboxNetworkAccess"),
                setting("security.disableYoloMode"),
                setting("general.checkpointing.enabled"),
                setting("privacy.usageStatisticsEnabled"),
            ],
            paths: vec![
                global(".gemini/settings.json"),
                shared(".gemini/settings.json"),
            ],
        },
        Spec {
            runtime: GithubCopilot,
            format: Jsonc,
            fields: vec![
                setting("disableAllHooks"),
                setting("includeCoAuthoredBy"),
                user("shellShortcut"),
                user("storeTokenPlaintext"),
            ],
            paths: vec![
                configured(&roots.copilot, "COPILOT_HOME", ".copilot", "settings.json"),
                shared(".github/copilot/settings.json"),
                repo_local,
            ],
        },
        Spec {
            runtime: Amp,
            format: Jsonc,
            fields: vec![
                user("amp.dangerouslyAllowAll"),
                user("amp.runner.env.enabled"),
                setting("amp.skills.disableClaudeCodeSkills"),
                setting("amp.skills.disableGlobalAgentsSkills"),
            ],
            paths: vec![
                global(".config/amp/settings.json"),
                global(".config/amp/settings.jsonc"),
                shared(".amp/settings.json"),
                shared(".amp/settings.jsonc"),
            ],
        },
        Spec {
            runtime: Zed,
            format: Jsonc,
            fields: vec![
                user("trust_all_worktrees"),
                uncertain("agent.tool_permissions.default"),
                uncertain("agent.auto_compact.enabled"),
            ],
            paths: vec![
                global(".config/zed/settings.json"),
                shared(".zed/settings.json"),
            ],
        },
        Spec {
            runtime: Antigravity,
            format: Json,
            fields: vec![
                user("agentMode"),
                user("toolPermission"),
                user("disableSlashCommands"),
            ],
            paths: vec![global(".gemini/antigravity-cli/settings.json")],
        },
        Spec {
            runtime: Warp,
            format: Toml,
            fields: vec![
                user("agents.profiles.agent_mode_execute_readonly_commands"),
                user("agents.profiles.agent_mode_coding_permissions"),
            ],
            paths: vec![global(".config/warp-terminal/settings.toml")],
        },
        Spec {
            runtime: Goose,
            format: Yaml,
            fields: vec![user("GOOSE_MODE"), user("GOOSE_TELEMETRY_ENABLED")],
            paths: vec![global(".config/goose/config.yaml")],
        },
        Spec {
            runtime: HermesAgent,
            format: Yaml,
            fields: vec![
                user("approvals.mode"),
                user("approvals.single_query_mode"),
                user("approvals.cron_mode"),
                user("approvals.unattended_mode"),
                user("security.redact_secrets"),
            ],
            paths: vec![configured(
                &roots.hermes,
                "HERMES_HOME",
                ".hermes",
                "config.yaml",
            )],
        },
        Spec {
            runtime: Continue,
            format: Yaml,
            fields: vec![user("schema")],
            paths: vec![global(".continue/config.yaml")],
        },
        Spec {
            runtime: Roo,
            format: Yaml,
            fields: vec![],
            paths: vec![shared(".roomodes")],
        },
        Spec {
            runtime: Cursor,
            format: Json,
            fields: vec![],
            paths: vec![global(".cursor/hooks.json"), shared(".cursor/hooks.json")],
        },
        Spec {
            runtime: Windsurf,
            format: Json,
            fields: vec![],
            paths: vec![
                global(".codeium/windsurf/hooks.json"),
                shared(".windsurf/hooks.json"),
            ],
        },
        Spec {
            runtime: DeepseekHarness,
            format: Opaque,
            fields: vec![],
            paths: vec![configured(
                &roots.dsh,
                "DSH_HOME",
                ".dsh",
                "cordis.patch.yml",
            )],
        },
        Spec {
            runtime: Cline,
            format: Opaque,
            fields: vec![],
            paths: vec![cline],
        },
    ]
}
