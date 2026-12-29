//! Fixed document locations plus immediate rule directories. Memory contents
//! are deliberately excluded, including from previews and snapshots.
use super::digest::children;
use crate::{
    codex,
    local::{Project, read_small},
    model::{ResourceId, RevisionId},
    registry::Runtime,
    settings::{Layer, MAX_SETTINGS, Status},
};
use serde::Serialize;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Family {
    Instruction,
    Rule,
    Memory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Selection {
    Preferred,
    Shadowed,
    Empty,
    Candidate,
    Unknown,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub runtime: Runtime,
    pub layer: Layer,
    pub family: Family,
    pub path: String,
    pub id: ResourceId,
    pub status: Status,
    pub revision: Option<RevisionId>,
    pub bytes: Option<u64>,
    pub selection: Selection,
    pub inferred: bool,
}

impl Document {
    fn read(
        project: &Project,
        runtime: Runtime,
        layer: Layer,
        family: Family,
        path: String,
        file: PathBuf,
    ) -> Self {
        let mut doc = Self {
            runtime,
            layer,
            family,
            id: project.workspace.resource(&path),
            path,
            status: Status::Unreadable,
            revision: None,
            bytes: None,
            selection: Selection::Unknown,
            inferred: false,
        };
        if !file.is_absolute() {
            return doc;
        }
        if family == Family::Memory {
            match fs::symlink_metadata(&file) {
                Ok(m) if m.is_file() && fs::canonicalize(&file).is_ok_and(|p| p == file) => {
                    doc.bytes = Some(m.len());
                    doc.selection = Selection::Candidate;
                    doc.status = Status::Parsed;
                }
                Err(e) if e.kind() == ErrorKind::NotFound => doc.status = Status::Missing,
                _ => {}
            }
            return doc;
        }
        match read_small(&file, MAX_SETTINGS) {
            Ok(bytes) => {
                doc.bytes = Some(bytes.len() as u64);
                doc.revision = Some(doc.id.revision(&bytes));
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    doc.status = Status::Parsed;
                    doc.selection = if text.trim_start_matches('\u{feff}').trim().is_empty() {
                        Selection::Empty
                    } else {
                        Selection::Candidate
                    };
                } else {
                    doc.status = Status::Invalid;
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => doc.status = Status::Missing,
            Err(_) => {}
        }
        doc
    }
}

fn codex_pair(project: &Project, home: &Path, layer: Layer, label: &str) -> [Document; 2] {
    let base = if layer == Layer::User {
        codex::user_root(project, home)
    } else {
        project.root.clone()
    };
    let mut docs = ["AGENTS.override.md", "AGENTS.md"].map(|name| {
        Document::read(
            project,
            Runtime::Codex,
            layer,
            Family::Instruction,
            format!("{label}{name}"),
            base.join(name),
        )
    });
    let mut preferred = false;
    let mut opaque = false;
    for doc in &mut docs {
        if doc.selection == Selection::Candidate {
            doc.selection = if preferred {
                Selection::Shadowed
            } else if opaque {
                Selection::Unknown
            } else {
                Selection::Preferred
            };
            preferred = true;
        }
        opaque |= !matches!(doc.status, Status::Parsed | Status::Missing);
    }
    docs
}

pub fn inspect(project: &Project, home: &Path) -> (Vec<Document>, usize) {
    use Layer::*;
    use Runtime::*;
    let mut documents = vec![];
    let mut gaps = 0;
    let user = if project.codex_home.is_some() {
        "$CODEX_HOME/"
    } else {
        "~/.codex/"
    };
    documents.extend(codex_pair(project, home, User, user));
    documents.extend(codex_pair(project, home, Project, ""));
    for (runtime, layer, relative) in [
        (ClaudeCode, User, ".claude/CLAUDE.md"),
        (ClaudeCode, Project, "CLAUDE.md"),
        (ClaudeCode, Project, ".claude/CLAUDE.md"),
        (ClaudeCode, Local, "CLAUDE.local.md"),
        (GithubCopilot, Project, ".github/copilot-instructions.md"),
        (Cursor, Project, ".cursorrules"),
        (Windsurf, Project, ".windsurfrules"),
        (Cline, Project, ".clinerules"),
        (GeminiCli, Project, "GEMINI.md"),
        (GeminiCli, User, ".gemini/GEMINI.md"),
    ] {
        let (path, file) = if layer == User {
            (format!("~/{relative}"), home.join(relative))
        } else {
            (relative.to_owned(), project.root.join(relative))
        };
        documents.push(Document::read(
            project,
            runtime,
            layer,
            Family::Instruction,
            path,
            file,
        ));
    }
    for (runtime, layer, relative) in [
        (ClaudeCode, User, ".claude/rules"),
        (ClaudeCode, Project, ".claude/rules"),
        (Cursor, Project, ".cursor/rules"),
        (Windsurf, Project, ".windsurf/rules"),
        (GithubCopilot, Project, ".github/instructions"),
        (Cline, Project, "memory-bank"),
    ] {
        let (prefix, base) = if layer == User {
            ("~/", home)
        } else {
            ("", project.root.as_path())
        };
        match children(&base.join(relative), 128) {
            Ok(entries) => {
                for (name, kind) in entries {
                    if !(name.ends_with(".md") || runtime == Cursor && name.ends_with(".mdc")) {
                        continue;
                    }
                    if !kind.is_file() {
                        gaps += 1;
                        continue;
                    }
                    let family = if runtime == Cline {
                        Family::Memory
                    } else {
                        Family::Rule
                    };
                    documents.push(Document::read(
                        project,
                        runtime,
                        layer,
                        family,
                        format!("{prefix}{relative}/{name}"),
                        base.join(relative).join(name),
                    ));
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(_) => gaps += 1,
        }
    }
    for name in ["MEMORY.md", "memory_summary.md"] {
        documents.push(Document::read(
            project,
            Codex,
            User,
            Family::Memory,
            format!("{user}memories/{name}"),
            codex::user_root(project, home).join("memories").join(name),
        ));
    }
    if let Some(path) = project.root.to_str() {
        let key = path
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>();
        let mut memory = Document::read(
            project,
            ClaudeCode,
            Local,
            Family::Memory,
            "~/.claude/projects/<project>/memory/MEMORY.md".to_owned(),
            home.join(".claude/projects")
                .join(key)
                .join("memory/MEMORY.md"),
        );
        memory.inferred = true;
        documents.push(memory);
    }
    (documents, gaps)
}
