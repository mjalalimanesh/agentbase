//! Coarse, local classifications from caller-supplied tool inputs. No free
//! text, arguments, destinations, paths or hashes of those values are saved.
use super::Tool;
use crate::health::credentials;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Command {
    Build,
    Test,
    Check,
    Install,
    VersionControl,
    Inspect,
    Transfer,
    Remove,
    Permissions,
    Interpreter,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Indicator {
    SensitivePath,
    CredentialPattern,
    PrivilegeRequest,
    RecursiveRemoval,
    OutboundOption,
    PolicyFile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Context {
    pub command: Option<Command>,
    pub indicators: BTreeSet<Indicator>,
}

fn path_signals(path: &str, signals: &mut BTreeSet<Indicator>) {
    let path = path
        .trim_matches(['\'', '"'])
        .to_ascii_lowercase()
        .replace('\\', "/");
    let file = path.rsplit('/').next().unwrap_or_default();
    if matches!(
        file,
        ".env" | ".netrc" | ".npmrc" | "credentials" | "id_rsa" | "id_ed25519" | "auth.json"
    ) || (file.starts_with(".env.")
        && !matches!(file, ".env.example" | ".env.sample" | ".env.template"))
        || file.ends_with(".pem")
        || file.ends_with(".p12")
    {
        signals.insert(Indicator::SensitivePath);
    }
    if [
        ".claude/settings.json",
        ".claude/settings.local.json",
        ".codex/config.toml",
        ".codex/hooks.json",
        ".mcp.json",
        "agents.md",
        "claude.md",
    ]
    .iter()
    .any(|p| path == *p || path.ends_with(&format!("/{p}")))
    {
        signals.insert(Indicator::PolicyFile);
    }
}

fn simple_command(raw: &str) -> &str {
    let raw = raw.trim();
    // Recognize a single common wrapper. Never expand substitutions or run it.
    for prefix in [
        "/bin/bash -lc ",
        "/bin/zsh -lc ",
        "/bin/sh -c ",
        "sh -c ",
        "bash -lc ",
    ] {
        if let Some(inner) = raw.strip_prefix(prefix) {
            for quote in ['\'', '"'] {
                if let Some(body) = inner
                    .strip_prefix(quote)
                    .and_then(|v| v.strip_suffix(quote))
                    && !body.contains(quote)
                {
                    return body;
                }
            }
        }
    }
    raw
}

pub(super) fn classify(tool: Tool, input: &Value) -> Option<Context> {
    let mut context = Context::default();
    let flags = &mut context.indicators;
    if matches!(tool, Tool::Read | Tool::Write | Tool::Search) {
        if let Some(path) = input["file_path"]
            .as_str()
            .or_else(|| input["path"].as_str())
        {
            path_signals(path, flags);
        }
        if let Some(changes) = input["changes"].as_array() {
            for row in changes.iter().take(128) {
                if let Some(path) = row["path"].as_str() {
                    path_signals(path, flags);
                }
            }
        }
    } else if tool == Tool::Shell {
        let raw = input["command"].as_str()?.trim();
        if raw.is_empty() || raw.len() > 32768 {
            return None;
        }
        let command = simple_command(raw);
        let mut words = command.split_ascii_whitespace();
        let mut first = words.next()?.rsplit('/').next()?;
        if matches!(first, "sudo" | "doas" | "runas") {
            flags.insert(Indicator::PrivilegeRequest);
            first = words.next().unwrap_or_default();
        }
        let args = words.take(256).collect::<Vec<_>>();
        let verb = args.first().copied().unwrap_or_default();
        let category = match (first, verb) {
            ("npm" | "pnpm" | "yarn" | "cargo" | "go" | "bun", "test" | "t")
            | ("pytest" | "jest" | "vitest", _) => Command::Test,
            ("cargo" | "go" | "npm" | "pnpm" | "yarn" | "bun", "build")
            | ("make" | "cmake" | "ninja", _) => Command::Build,
            ("npm" | "pnpm" | "yarn" | "bun", "run") => match args.get(1).copied() {
                Some("test") => Command::Test,
                Some("build") => Command::Build,
                Some("lint" | "typecheck" | "check") => Command::Check,
                _ => Command::Other,
            },
            ("cargo", "check" | "clippy" | "fmt") | ("eslint" | "tsc" | "ruff", _) => {
                Command::Check
            }
            (
                "npm" | "pnpm" | "yarn" | "bun" | "pip" | "pip3" | "cargo" | "uv",
                "install" | "ci" | "add",
            ) => Command::Install,
            ("git" | "hg" | "svn", _) => Command::VersionControl,
            (
                "ls" | "pwd" | "cat" | "head" | "tail" | "grep" | "rg" | "find" | "stat" | "less",
                _,
            ) => Command::Inspect,
            ("curl" | "wget" | "scp" | "rsync", _) => Command::Transfer,
            ("rm" | "rmdir" | "del", _) => Command::Remove,
            ("chmod" | "chown" | "chgrp", _) => Command::Permissions,
            (
                "node" | "python" | "python3" | "sh" | "bash" | "zsh" | "php" | "ruby"
                | "powershell",
                _,
            ) => Command::Interpreter,
            _ => Command::Other,
        };
        if category == Command::Remove
            && args.iter().any(|a| {
                *a == "--recursive"
                    || (a.starts_with('-') && !a.starts_with("--") && a.contains(['r', 'R']))
            })
        {
            flags.insert(Indicator::RecursiveRemoval);
        }
        if category == Command::Transfer
            && args.iter().any(|a| {
                matches!(
                    *a,
                    "-T" | "-F"
                        | "-d"
                        | "--upload-file"
                        | "--data"
                        | "--data-binary"
                        | "--form"
                        | "--post-file"
                ) || a.starts_with("--upload-file=")
                    || a.starts_with("--post-file=")
            })
        {
            flags.insert(Indicator::OutboundOption);
        }
        if credentials::detected(command) {
            flags.insert(Indicator::CredentialPattern);
        }
        if matches!(
            category,
            Command::Inspect | Command::Transfer | Command::Remove | Command::Permissions
        ) {
            for arg in &args {
                path_signals(arg.trim_start_matches('@'), flags);
            }
        }
        context.command = Some(category);
    }
    (context != Context::default()).then_some(context)
}
