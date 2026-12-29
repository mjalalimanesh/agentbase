//! Interpret a deliberately small command grammar. Never call a shell,
//! resolve PATH, expand environment variables or follow script symlinks.
use super::Handler;
use crate::local::{Project, read_small};
use crate::model::RevisionId;
use jsonc_parser::ast::Object;
use serde::{Deserialize, Serialize};
use std::{io::ErrorKind, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Interpreter {
    Node,
    Python3,
    Bash,
    Sh,
    Direct,
}

impl Interpreter {
    pub fn name(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Python3 => "python3",
            Self::Sh => "sh",
            Self::Bash => "bash",
            Self::Direct => "",
        }
    }
    fn identify(executable: &str) -> Option<Self> {
        [Self::Node, Self::Python3, Self::Sh, Self::Bash]
            .into_iter()
            .find(|i| i.name() == executable)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Base {
    SessionStart,
    RuntimeDirectory,
    GitRoot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetStatus {
    Present,
    Missing,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Script {
    pub interpreter: Interpreter,
    pub path: String,
    pub base: Base,
    pub status: TargetStatus,
    pub revision: Option<RevisionId>,
}

pub(crate) fn safe_path(path: &str) -> bool {
    let text = path.to_ascii_lowercase();
    !path.is_empty()
        && path.len() <= 180
        && path.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && !part.starts_with('-')
                && part.len() <= 64
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        && ![
            "secret",
            "password",
            "token",
            "credential",
            "apikey",
            "api-key",
            "api_key",
            "private_key",
            ".env",
            "sk-",
            "ghp_",
            "akia",
            "xoxb-",
        ]
        .iter()
        .any(|needle| text.contains(needle))
        && matches!(
            Path::new(path).extension().and_then(|s| s.to_str()),
            Some("sh" | "bash" | "js" | "ts" | "cjs" | "mjs" | "py" | "rb" | "ps1")
        )
}

pub(crate) fn resolve(
    project: &Project,
    interpreter: Interpreter,
    path: &str,
    base: Base,
) -> Option<Script> {
    if !safe_path(path) {
        return None;
    }
    let (status, revision) = match read_small(&project.root.join(path), 1024 * 1024) {
        Ok(bytes) => (
            TargetStatus::Present,
            Some(project.workspace.resource(path).revision(&bytes)),
        ),
        Err(e) if e.kind() == ErrorKind::NotFound => (TargetStatus::Missing, None),
        Err(_) => (TargetStatus::Unreadable, None),
    };
    Some(Script {
        interpreter,
        path: path.to_owned(),
        base,
        status,
        revision,
    })
}

pub(crate) fn analyze(project: &Project, handler: &Object<'_>) -> Option<Script> {
    if Handler::parse(handler) != Handler::Command {
        return None;
    }
    let cmd = handler.get_string("command")?.value.trim();
    let (interpreter, argument) = if let Some(args) = handler.get("args") {
        let args = &args.value.as_array()?.elements;
        match args.as_slice() {
            [arg] => (
                Interpreter::identify(cmd)?,
                arg.as_string_lit()?.value.as_ref(),
            ),
            [] => (Interpreter::Direct, cmd),
            _ => return None,
        }
    } else if let Some((exe, rest)) = cmd.split_once(' ')
        && let Some(i) = Interpreter::identify(exe)
    {
        (i, rest.trim())
    } else {
        (Interpreter::Direct, cmd)
    };
    let path = argument
        .strip_prefix('"')
        .and_then(|p| p.strip_suffix('"'))
        .unwrap_or(argument);
    let (base, relative) = if let Some(p) = path
        .strip_prefix("${CLAUDE_PROJECT_DIR}/")
        .or_else(|| path.strip_prefix("$CLAUDE_PROJECT_DIR/"))
    {
        (Base::SessionStart, p)
    } else if let Some(p) = path.strip_prefix("$(git rev-parse --show-toplevel)/") {
        (Base::GitRoot, p)
    } else {
        (
            Base::RuntimeDirectory,
            path.strip_prefix("./").unwrap_or(path),
        )
    };
    resolve(project, interpreter, relative, base)
}
