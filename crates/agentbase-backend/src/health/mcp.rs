//! Inspect bounded, explicitly scoped declarations. No environment expansion,
//! OAuth cache, PATH lookup, process execution, HTTP request or DNS resolution.
use super::credentials::{binding, detected, literal, sensitive_key};
use crate::codex::{self, PROJECT_PATH};
use crate::hooks::{self, Base, Interpreter, TargetStatus};
use crate::json_file;
use crate::local::{Project, read_small};
use crate::model::{ResourceId, RevisionId};
use crate::registry::Runtime;
use crate::settings::{Layer, MAX_SETTINGS, Status};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeSet, io::ErrorKind, path::Path};
use toml_edit::{Document, Item};
use url::{Host, Url};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Transport {
    Stdio,
    Tls,
    Loopback,
    Cleartext,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Auth {
    Environment,
    Header,
    Embedded,
    OAuthHint,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    #[cfg(target_os = "linux")]
    #[serde(skip)]
    pub(crate) declaration: crate::model::DigestId,
    pub id: ResourceId,
    pub revision: RevisionId,
    pub position: usize,
    pub transport: Transport,
    pub authentication: BTreeSet<Auth>,
    pub credential: bool,
    pub dependency: Option<TargetStatus>,
    pub disabled: bool,
    pub invalid: bool,
    pub allowed_tools: Option<usize>,
    pub denied_tools: Option<usize>,
    pub overlapping: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub runtime: Runtime,
    pub path: &'static str,
    pub layer: Layer,
    pub status: Status,
    pub truncated: bool,
    pub servers: Vec<Server>,
}

impl Server {
    fn evaluate(&mut self, project: &Project, runtime: Runtime, raw: &Value) {
        let codex = runtime == Runtime::Codex;
        let url = raw.get("url");
        let command = raw.get("command");
        let typ = raw.get("type").and_then(Value::as_str);
        if let Some(s) = url.and_then(Value::as_str)
            && let Ok(parsed) = Url::parse(s)
        {
            if !parsed.username().is_empty()
                || parsed.password().is_some()
                || parsed
                    .query_pairs()
                    .any(|(k, v)| sensitive_key(&k) && literal(&v))
            {
                self.authentication.insert(Auth::Embedded);
                self.credential = true;
            }
            let local = match parsed.host() {
                Some(Host::Ipv4(addr)) => addr.is_loopback(),
                Some(Host::Ipv6(addr)) => addr.is_loopback(),
                Some(Host::Domain(name)) => name.trim_end_matches('.') == "localhost",
                None => false,
            };
            self.transport = match parsed.scheme() {
                "https" | "wss" => Transport::Tls,
                "http" | "ws" if local => Transport::Loopback,
                "http" | "ws" => Transport::Cleartext,
                _ => Transport::Unknown,
            };
            self.invalid = command.is_some()
                || self.transport == Transport::Unknown
                || match (codex, typ) {
                    (true, _) | (false, Some("http" | "streamable-http" | "sse")) => {
                        !matches!(parsed.scheme(), "https" | "http")
                    }
                    (false, Some("ws")) => !matches!(parsed.scheme(), "ws" | "wss"),
                    _ => true,
                };
        } else if let Some(cmd) = command
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            self.transport = Transport::Stdio;
            self.invalid =
                url.is_some() || (!codex && raw.get("type").is_some() && typ != Some("stdio"));
            let args = raw.get("args");
            if args.is_some_and(|a| !a.as_array().is_some_and(|v| v.iter().all(Value::is_string))) {
                self.invalid = true;
            }
            // A relative script can only be checked against this project as a candidate.
            let dep = if cmd.starts_with("./") || (cmd.contains('/') && !cmd.starts_with('/')) {
                Some(cmd)
            } else if matches!(cmd, "sh" | "bash" | "node" | "python3" | "python") {
                args.and_then(|a| a.get(0)).and_then(Value::as_str)
            } else {
                None
            };
            if let Some(target) = dep
                && raw.get("cwd").is_none()
            {
                self.dependency = hooks::resolve(
                    project,
                    Interpreter::Direct,
                    target.strip_prefix("./").unwrap_or(target),
                    Base::RuntimeDirectory,
                )
                .map(|s| s.status);
            }
            if let Some(args) = args.and_then(Value::as_array) {
                self.credential |= args.windows(2).any(|w| {
                    w[0].as_str()
                        .is_some_and(|s| s.starts_with('-') && sensitive_key(s))
                        && w[1].as_str().is_some_and(literal)
                });
            }
        } else {
            self.invalid = true;
        }
        for key in ["headers", "http_headers", "env"] {
            if let Some(fields) = raw.get(key) {
                let Some(fields) = fields.as_object() else {
                    self.invalid = true;
                    continue;
                };
                for (name, value) in fields {
                    let Some(value) = value.as_str() else {
                        self.invalid = true;
                        continue;
                    };
                    if !sensitive_key(name) {
                        continue;
                    }
                    if key != "env" {
                        self.authentication.insert(Auth::Header);
                    }
                    if binding(value) {
                        self.authentication.insert(Auth::Environment);
                    } else if literal(value) {
                        self.authentication.insert(Auth::Embedded);
                        self.credential = true;
                    }
                }
            }
        }
        if raw
            .get("bearer_token_env_var")
            .is_some_and(Value::is_string)
            || raw
                .get("env_http_headers")
                .and_then(Value::as_object)
                .is_some_and(|m| m.keys().any(|k| sensitive_key(k)))
            || raw
                .get("env_vars")
                .and_then(Value::as_array)
                .is_some_and(|a| a.iter().any(|v| v.as_str().is_some_and(sensitive_key)))
        {
            self.authentication.insert(Auth::Environment);
        }
        if raw.get("oauth").is_some()
            || raw.get("scopes").is_some()
            || raw.get("oauth_resource").is_some()
        {
            self.authentication.insert(Auth::OAuthHint);
        }
        if codex {
            self.disabled = raw.get("enabled").and_then(Value::as_bool) == Some(false);
            self.invalid |= raw.get("enabled").is_some_and(|v| !v.is_boolean());
            for (key, result) in [
                ("enabled_tools", &mut self.allowed_tools),
                ("disabled_tools", &mut self.denied_tools),
            ] {
                if let Some(list) = raw.get(key) {
                    *result = list
                        .as_array()
                        .filter(|a| a.iter().all(Value::is_string))
                        .map(Vec::len);
                    self.invalid |= result.is_none();
                }
            }
        }
    }
}

impl Source {
    fn add(&mut self, project: &Project, name: &str, raw: &Value) {
        if self.servers.len() >= 128 {
            self.truncated = true;
            return;
        }
        let bytes = serde_json::to_vec(raw).expect("JSON value");
        let id = project
            .workspace
            .resource(&format!("mcp/v1/{:?}/{name}", self.runtime));
        let mut server = Server {
            #[cfg(target_os = "linux")]
            declaration: crate::model::DigestId::derive(&[b"mcp-declaration/v1", &bytes]),
            revision: id.revision(&bytes),
            id,
            position: self.servers.len() + 1,
            transport: Transport::Unknown,
            authentication: BTreeSet::new(),
            credential: std::str::from_utf8(&bytes).is_ok_and(detected),
            dependency: None,
            disabled: false,
            invalid: false,
            overlapping: false,
            allowed_tools: None,
            denied_tools: None,
        };
        server.evaluate(project, self.runtime, raw);
        server.invalid |= name.trim().is_empty();
        self.servers.push(server);
    }

    fn parse(&mut self, project: &Project, text: &str) -> Option<()> {
        if self.runtime == Runtime::Codex {
            let document = Document::parse(text).ok()?;
            if let Some(servers) = document.get("mcp_servers") {
                for (name, server) in servers.as_table_like()?.iter().take(129) {
                    self.add(project, name, &from_toml(server));
                }
            }
        } else {
            json_file::object(text).ok()?;
            let root: Value = serde_json::from_str(text).ok()?;
            let obj = if self.layer == Layer::Local {
                let Some(projects) = root.get("projects") else {
                    return Some(());
                };
                let Some(entry) = projects.as_object()?.get(project.root.to_str()?) else {
                    return Some(());
                };
                entry.as_object()?
            } else {
                root.as_object()?
            };
            if let Some(servers) = obj.get("mcpServers") {
                // serde_json's ordered map gives a stable alphabetical index.
                for (name, server) in servers.as_object()?.iter().take(129) {
                    self.add(project, name, server);
                }
            } else if self.layer == Layer::Project {
                return None;
            }
        }
        Some(())
    }
}

fn from_toml(item: &Item) -> Value {
    if let Some(table) = item.as_table_like() {
        return Value::Object(
            table
                .iter()
                .map(|(k, v)| (k.to_owned(), from_toml(v)))
                .collect(),
        );
    }
    if let Some(array) = item.as_array() {
        return Value::Array(
            array
                .iter()
                .map(|v| from_toml(&Item::Value(v.clone())))
                .collect(),
        );
    }
    if let Some(value) = item.as_bool() {
        return Value::Bool(value);
    }
    if let Some(value) = item.as_str() {
        return Value::String(value.to_owned());
    }
    if let Some(value) = item.as_integer() {
        return Value::from(value);
    }
    Value::Null
}

pub fn inspect(project: &Project, home: &Path) -> Vec<Source> {
    let mut sources = Vec::new();
    let mut seen = BTreeSet::new();
    let mut repeated = BTreeSet::new();
    for (runtime, layer, path, file) in [
        (
            Runtime::ClaudeCode,
            Layer::User,
            "~/.claude.json",
            home.join(".claude.json"),
        ),
        (
            Runtime::ClaudeCode,
            Layer::Project,
            ".mcp.json",
            project.root.join(".mcp.json"),
        ),
        (
            Runtime::ClaudeCode,
            Layer::Local,
            "~/.claude.json",
            home.join(".claude.json"),
        ),
        (
            Runtime::Codex,
            Layer::User,
            if project.codex_home.is_some() {
                "$CODEX_HOME/config.toml"
            } else {
                "~/.codex/config.toml"
            },
            codex::user_root(project, home).join("config.toml"),
        ),
        (
            Runtime::Codex,
            Layer::Project,
            PROJECT_PATH,
            project.root.join(PROJECT_PATH),
        ),
    ] {
        let mut source = Source {
            runtime,
            path,
            layer,
            status: Status::Missing,
            truncated: false,
            servers: vec![],
        };
        source.status = match read_small(&file, MAX_SETTINGS) {
            Ok(bytes) => {
                if std::str::from_utf8(&bytes)
                    .ok()
                    .and_then(|s| source.parse(project, s))
                    .is_some()
                {
                    Status::Parsed
                } else {
                    Status::Invalid
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Status::Missing,
            Err(_) => Status::Unreadable,
        };
        for server in &source.servers {
            if !seen.insert(server.id.clone()) {
                repeated.insert(server.id.clone());
            }
        }
        sources.push(source);
    }
    for s in sources.iter_mut().flat_map(|s| &mut s.servers) {
        s.overlapping = repeated.contains(&s.id);
    }
    sources
}
