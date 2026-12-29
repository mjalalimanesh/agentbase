//! Scoped declarations from the default Codex user file (or CODEX_HOME)
//! and a single project's TOML. Runtime trust and policy are independent.
use crate::local::{LocalError, Project, now_ms, read_small};
use crate::model::RevisionId;
use crate::settings::{Layer, MAX_SETTINGS, Status};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use toml_edit::{Document, Item};

pub const PROJECT_PATH: &str = ".codex/config.toml";
pub fn user_root(project: &Project, home: &Path) -> PathBuf {
    project
        .codex_home
        .clone()
        .unwrap_or_else(|| home.join(".codex"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Field {
    #[serde(rename = "sandbox_mode")]
    Sandbox,
    #[serde(rename = "default_permissions")]
    Profile,
    #[serde(rename = "approval_policy")]
    Approvals,
    #[serde(rename = "sandbox_workspace_write.network_access")]
    Network,
    #[serde(rename = "web_search")]
    Search,
    #[serde(rename = "features.hooks")]
    Hooks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Value {
    ReadOnly,
    WorkspaceWrite,
    DangerFullAccess,
    OnRequest,
    Never,
    Enabled,
    Disabled,
    Cached,
    Live,
    CustomProfile,
    Granular,
    Unsupported,
}

impl Field {
    pub const ALL: [Self; 6] = [
        Self::Sandbox,
        Self::Profile,
        Self::Approvals,
        Self::Network,
        Self::Search,
        Self::Hooks,
    ];

    fn keys(self) -> &'static [&'static str] {
        match self {
            Self::Sandbox => &["sandbox_mode"],
            Self::Profile => &["default_permissions"],
            Self::Approvals => &["approval_policy"],
            Self::Network => &["sandbox_workspace_write", "network_access"],
            Self::Search => &["web_search"],
            Self::Hooks => &["features", "hooks"],
        }
    }
    pub(crate) fn find(self, root: &Item) -> Result<Option<&Item>, ()> {
        let mut current = root;
        for key in self.keys() {
            let table = current.as_table_like().ok_or(())?;
            let Some(entry) = table.get(key) else {
                return Ok(None);
            };
            current = entry;
        }
        Ok(Some(current))
    }

    fn parse(self, item: &Item) -> Value {
        use Value::*;
        match (self, item.as_str(), item.as_bool()) {
            (Self::Sandbox, Some("read-only"), _) | (Self::Profile, Some(":read-only"), _) => {
                ReadOnly
            }
            (Self::Sandbox, Some("workspace-write"), _)
            | (Self::Profile, Some(":workspace"), _) => WorkspaceWrite,
            (Self::Sandbox, Some("danger-full-access"), _)
            | (Self::Profile, Some(":danger-full-access"), _) => DangerFullAccess,
            (Self::Profile, Some(_), _) => CustomProfile,
            (Self::Approvals, Some("on-request"), _) => OnRequest,
            (Self::Approvals, Some("never"), _) => Never,
            (Self::Approvals, _, _) if item.get("granular").is_some_and(Item::is_table_like) => {
                Granular
            }
            (Self::Network | Self::Hooks, _, Some(true)) => Enabled,
            (Self::Network | Self::Hooks, _, Some(false)) | (Self::Search, Some("disabled"), _) => {
                Disabled
            }
            (Self::Search, Some("cached"), _) => Cached,
            (Self::Search, Some("live"), _) => Live,
            _ => Unsupported,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub layer: Layer,
    pub path: &'static str,
    pub revision: Option<RevisionId>,
    pub status: Status,
    #[serde(skip)]
    pub(crate) credential: bool,
    pub values: BTreeMap<Field, Value>,
    pub extra_roots: Option<usize>,
    #[serde(skip)]
    pub(crate) roots_revision: Option<RevisionId>,
    pub inline_hooks: bool,
    pub mcp_count: Option<usize>,
    pub has_profiles: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub key: Field,
    pub winner: Option<Layer>,
    pub value: Option<Value>,
    pub conflict: bool,
    pub incomplete: bool,
    pub editable: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub observed_at: u64,
    pub sources: Vec<Source>,
    pub resolutions: Vec<Resolution>,
    pub mixed_permissions: bool,
}

impl Source {
    fn read(project: &Project, path: &'static str, file: PathBuf, layer: Layer) -> Self {
        let mut src = Self {
            layer,
            path,
            revision: None,
            credential: false,
            status: Status::Unreadable,
            values: BTreeMap::new(),
            extra_roots: None,
            roots_revision: None,
            inline_hooks: false,
            mcp_count: None,
            has_profiles: false,
        };
        if !file.is_absolute() {
            return src;
        }
        let bytes = match read_small(&file, MAX_SETTINGS) {
            Ok(bytes) => bytes,
            Err(e) => {
                if e.kind() == ErrorKind::NotFound {
                    src.status = Status::Missing;
                }
                return src;
            }
        };
        src.credential =
            std::str::from_utf8(&bytes).is_ok_and(crate::health::credentials::detected);
        src.revision = Some(project.workspace.resource(path).revision(&bytes));
        let Some(doc) = std::str::from_utf8(&bytes)
            .ok()
            .and_then(|s| Document::parse(s).ok())
        else {
            src.status = Status::Invalid;
            return src;
        };
        src.status = Status::Parsed;
        for field in Field::ALL {
            let value = match field.find(doc.as_item()) {
                Ok(Some(item)) => field.parse(item),
                Ok(None) => continue,
                Err(_) => Value::Unsupported,
            };
            src.values.insert(field, value);
        }
        src.extra_roots = doc
            .get("sandbox_workspace_write")
            .and_then(|s| s.get("writable_roots"))
            .and_then(Item::as_array)
            .filter(|a| a.iter().all(|v| v.is_str()))
            .map(|a| a.len());
        src.roots_revision = doc
            .get("sandbox_workspace_write")
            .and_then(|s| s.get("writable_roots"))
            .and_then(Item::as_array)
            .and_then(|a| a.span())
            .map(|range| {
                project
                    .workspace
                    .resource("codex/roots")
                    .revision(&bytes[range])
            });
        src.inline_hooks = doc.get("hooks").is_some();
        src.mcp_count = doc
            .get("mcp_servers")
            .and_then(Item::as_table_like)
            .map(|v| v.len());
        src.has_profiles = doc.get("profiles").is_some() || doc.get("profile").is_some();
        src
    }
}

pub fn inspect(project: &Project, home: &Path) -> Result<Report, LocalError> {
    let user_path = if project.codex_home.is_some() {
        "$CODEX_HOME/config.toml"
    } else {
        "~/.codex/config.toml"
    };
    let sources = vec![
        Source::read(
            project,
            user_path,
            user_root(project, home).join("config.toml"),
            Layer::User,
        ),
        Source::read(
            project,
            PROJECT_PATH,
            project.root.join(PROJECT_PATH),
            Layer::Project,
        ),
    ];
    let declared = |key| sources.iter().any(|s| s.values.contains_key(&key));
    let mixed_permissions = declared(Field::Profile)
        && (declared(Field::Sandbox)
            || declared(Field::Network)
            || sources.iter().any(|s| s.extra_roots.is_some()));
    let resolutions = Field::ALL
        .iter()
        .map(|&key| {
            let mut result = Resolution {
                key,
                winner: None,
                value: None,
                conflict: false,
                incomplete: false,
                editable: false,
            };
            for source in &sources {
                let value = source.values.get(&key).copied();
                if !matches!(source.status, Status::Parsed | Status::Missing)
                    || value == Some(Value::Unsupported)
                {
                    result.incomplete = true;
                    result.winner = None;
                    result.value = None;
                } else if let Some(v) = value {
                    result.conflict |= result.value.is_some_and(|prior| prior != v);
                    result.winner = Some(source.layer);
                    result.value = Some(v);
                    result.incomplete |= matches!(v, Value::CustomProfile | Value::Granular);
                }
            }
            if mixed_permissions && matches!(key, Field::Sandbox | Field::Network | Field::Profile)
            {
                result.conflict = true;
                result.incomplete = true;
                result.winner = None;
                result.value = None;
            }
            result.editable = cfg!(target_os = "linux")
                && result.winner == Some(Layer::Project)
                && !result.incomplete
                && matches!(
                    key,
                    Field::Network | Field::Search | Field::Approvals | Field::Hooks
                );
            result
        })
        .collect();
    Ok(Report {
        observed_at: now_ms()?,
        sources,
        resolutions,
        mixed_permissions,
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn change(
    text: &str,
    key: Field,
    value: Value,
) -> Result<(String, crate::edits::Delta), crate::edits::EditError> {
    use crate::edits::{Delta, EditError};
    let doc = Document::parse(text).map_err(|_| EditError::Unsupported)?;
    let existing = key
        .find(doc.as_item())
        .ok()
        .flatten()
        .ok_or(EditError::Unsupported)?;
    let span = existing.span().ok_or(EditError::Unsupported)?;
    let before = key.parse(existing);
    if before == value {
        return Err(EditError::NoChange);
    }
    let next = match (key, value) {
        (Field::Network | Field::Hooks, Value::Enabled) => "true",
        (Field::Network | Field::Hooks, Value::Disabled) => "false",
        (Field::Search, Value::Disabled) => "\"disabled\"",
        (Field::Search, Value::Cached) => "\"cached\"",
        (Field::Search, Value::Live) => "\"live\"",
        (Field::Approvals, Value::OnRequest) => "\"on-request\"",
        (Field::Approvals, Value::Never) => "\"never\"",
        _ => return Err(EditError::Unsupported),
    };
    let mut output = text.to_owned();
    output.replace_range(span, next);
    let check = Document::parse(output.as_str()).map_err(|_| EditError::Unsupported)?;
    if key
        .find(check.as_item())
        .ok()
        .flatten()
        .map(|it| key.parse(it))
        != Some(value)
    {
        return Err(EditError::Unsupported);
    }
    Ok((
        output,
        Delta::Codex {
            key,
            before,
            after: value,
        },
    ))
}
