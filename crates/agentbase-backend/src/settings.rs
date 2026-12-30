//! Claude Code file declarations. Command-line flags, managed settings and
//! runtime trust decisions remain outside this file-only comparison.
use crate::json_file::{self, SyntaxError};
use crate::local::{LocalError, Project, now_ms, read_small};
use crate::model::{ResourceId, RevisionId, Workspace};
use jsonc_parser::ast::Object;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const MAX_SETTINGS: u64 = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layer {
    User,
    Project,
    Local,
}

impl Layer {
    pub const ALL: [Self; 3] = [Self::User, Self::Project, Self::Local];

    pub fn path(self) -> &'static str {
        match self {
            Self::User => "~/.claude/settings.json",
            Self::Project => ".claude/settings.json",
            Self::Local => ".claude/settings.local.json",
        }
    }

    pub fn resolve(self, home: &Path, project: &Project) -> PathBuf {
        match self {
            Self::User => home.join(".claude/settings.json"),
            _ => project.root.join(self.path()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Key {
    DisableAllHooks,
    ShowTurnDuration,
    SpinnerTipsEnabled,
}

impl Key {
    pub const ALL: [Self; 3] = [
        Self::DisableAllHooks,
        Self::ShowTurnDuration,
        Self::SpinnerTipsEnabled,
    ];

    pub fn spelling(self) -> &'static str {
        match self {
            Self::DisableAllHooks => "disableAllHooks",
            Self::ShowTurnDuration => "showTurnDuration",
            Self::SpinnerTipsEnabled => "spinnerTipsEnabled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Missing,
    Unreadable,
    Invalid,
    Ambiguous,
    /// File revision only. No settings parser ran.
    Observed,
    Parsed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Policy {
    Allow,
    Ask,
    Deny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolClass {
    Shell,
    Read,
    Edit,
    Network,
    Mcp,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: ResourceId,
    pub layer: Layer,
    pub policy: Policy,
    pub tool: ToolClass,
    pub broad: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSource {
    pub layer: Layer,
    pub path: &'static str,
    pub status: Status,
    #[serde(skip)]
    pub(crate) credential: bool,
    pub revision: Option<RevisionId>,
    pub values: BTreeMap<Key, bool>,
    pub rules: BTreeSet<Rule>,
    pub unknown_keys: usize,
    pub extended_syntax: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub key: Key,
    pub winner: Option<Layer>,
    pub value: Option<bool>,
    pub conflict: bool,
    pub incomplete: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsReport {
    pub observed_at: u64,
    pub sources: Vec<SettingsSource>,
    pub resolutions: Vec<Resolution>,
    pub editable: bool,
}

impl SettingsSource {
    fn empty(layer: Layer) -> Self {
        Self {
            layer,
            path: layer.path(),
            status: Status::Missing,
            revision: None,
            credential: false,
            values: BTreeMap::new(),
            rules: BTreeSet::new(),
            unknown_keys: 0,
            extended_syntax: false,
        }
    }

    fn parse(&mut self, workspace: &Workspace, text: &str) -> Result<(), SyntaxError> {
        let root = json_file::object(text)?;
        self.extended_syntax = serde_json::from_str::<serde_json::Value>(text).is_err();
        let mut values = BTreeMap::new();
        for key in Key::ALL {
            if let Some(item) = root.get(key.spelling()) {
                let Some(boolean) = item.value.as_boolean_lit() else {
                    return Err(SyntaxError::Invalid);
                };
                values.insert(key, boolean.value);
            }
        }
        self.rules = rules(workspace, self.layer, &root)?;
        self.unknown_keys = root.properties.len() - values.len();
        self.values = values;
        Ok(())
    }
}

fn rules(
    workspace: &Workspace,
    layer: Layer,
    root: &Object<'_>,
) -> Result<BTreeSet<Rule>, SyntaxError> {
    let mut rules = BTreeSet::new();
    let Some(value) = root.get("permissions") else {
        return Ok(rules);
    };
    let permissions = value.value.as_object().ok_or(SyntaxError::Invalid)?;
    for (name, policy) in [
        ("allow", Policy::Allow),
        ("ask", Policy::Ask),
        ("deny", Policy::Deny),
    ] {
        let Some(value) = permissions.get(name) else {
            continue;
        };
        let array = value.value.as_array().ok_or(SyntaxError::Invalid)?;
        for entry in &array.elements {
            let text = entry
                .as_string_lit()
                .ok_or(SyntaxError::Invalid)?
                .value
                .trim();
            if text.is_empty() || rules.len() >= 2000 {
                return Err(SyntaxError::Invalid);
            }
            let (verb, pattern) = text.split_once('(').unwrap_or((text, ""));
            let tool = match verb {
                "Bash" | "PowerShell" => ToolClass::Shell,
                "Read" | "Glob" | "Grep" => ToolClass::Read,
                "Edit" | "Write" => ToolClass::Edit,
                "WebFetch" | "WebSearch" => ToolClass::Network,
                name if name.starts_with("mcp__") => ToolClass::Mcp,
                _ => ToolClass::Other,
            };
            rules.insert(Rule {
                id: workspace.resource(&format!("claude/rule/{text}")),
                layer,
                policy,
                tool,
                broad: matches!(pattern, "" | "*)" | "**)" | "/**)"),
            });
        }
    }
    Ok(rules)
}

pub fn inspect(project: &Project, home: &Path) -> Result<SettingsReport, LocalError> {
    let sources: Vec<_> = Layer::ALL
        .into_iter()
        .map(|layer| {
            let mut source = SettingsSource::empty(layer);
            let path = layer.resolve(home, project);
            match read_small(&path, MAX_SETTINGS) {
                Ok(bytes) => {
                    source.credential =
                        std::str::from_utf8(&bytes).is_ok_and(crate::health::credentials::detected);
                    source.revision =
                        Some(project.workspace.resource(source.path).revision(&bytes));
                    source.status = match std::str::from_utf8(&bytes)
                        .map_err(|_| SyntaxError::Invalid)
                        .and_then(|text| source.parse(&project.workspace, text))
                    {
                        Ok(()) => Status::Parsed,
                        Err(SyntaxError::Ambiguous) => Status::Ambiguous,
                        Err(SyntaxError::Invalid) => Status::Invalid,
                    };
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(_) => source.status = Status::Unreadable,
            }
            source
        })
        .collect();
    let resolutions = Key::ALL
        .into_iter()
        .map(|key| {
            let mut result = Resolution {
                key,
                winner: None,
                value: None,
                conflict: false,
                incomplete: false,
            };
            for source in &sources {
                match source.status {
                    Status::Missing => {}
                    Status::Parsed => {
                        if let Some(&value) = source.values.get(&key) {
                            result.conflict |= result.value.is_some_and(|v| v != value);
                            result.winner = Some(source.layer);
                            result.value = Some(value);
                        }
                    }
                    _ => {
                        result.incomplete = true;
                        result.winner = None;
                        result.value = None;
                    }
                }
            }
            result
        })
        .collect();
    Ok(SettingsReport {
        sources,
        resolutions,
        observed_at: now_ms()?,
        editable: cfg!(target_os = "linux"),
    })
}
