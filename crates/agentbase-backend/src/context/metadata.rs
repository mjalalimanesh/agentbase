use super::{Bundle, Dependency, DependencyKind, Integrity, Origin};
use crate::{
    json_file,
    local::{Project, read_small},
    model::{DigestId, ResourceId},
    settings::{MAX_SETTINGS, Status},
};
use serde_json::Value;
use std::{collections::BTreeSet, io::ErrorKind, path::Path};
use url::Url;

fn safe_name(value: &str) -> Option<&str> {
    (!value.is_empty()
        && value.len() <= 96
        && !value.starts_with(['.', '/'])
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.@/".contains(&b))
        && !value.contains("..")
        && !value.contains("//")
        && !crate::health::credentials::detected(value))
    .then_some(value)
}

fn version(value: &str) -> Option<&str> {
    let number = value.strip_prefix('v').unwrap_or(value);
    (number.len() <= 40
        && number.split('.').count() == 3
        && number
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|n| n.is_ascii_digit())))
    .then_some(value)
}

fn commit(value: &str) -> Option<String> {
    (matches!(value.len(), 40 | 64) && value.bytes().all(|c| c.is_ascii_hexdigit()))
        .then(|| value.to_ascii_lowercase())
}

pub(super) fn json(path: &Path) -> Result<Value, Status> {
    let bytes = read_small(path, MAX_SETTINGS).map_err(|e| {
        if e.kind() == ErrorKind::NotFound {
            Status::Missing
        } else {
            Status::Unreadable
        }
    })?;
    let text = std::str::from_utf8(&bytes).map_err(|_| Status::Invalid)?;
    json_file::object(text).map_err(|_| Status::Invalid)?;
    serde_json::from_str(text).map_err(|_| Status::Invalid)
}

impl Bundle {
    fn set_origin(&mut self, project: &Project, raw: &str, kind: Option<&str>) {
        if raw.is_empty() {
            return;
        }
        self.origin_id = Some(project.workspace.resource(&format!("origin/v1/{raw}")));
        let url = Url::parse(raw.trim_start_matches("git+")).ok();
        let repository = if let Some(url) = url.as_ref() {
            if url.scheme() == "https"
                && url.username().is_empty()
                && url.password().is_none()
                && matches!(url.host_str(), Some("github.com" | "gitlab.com"))
            {
                safe_name(url.path().trim_start_matches('/').trim_end_matches(".git"))
            } else {
                None
            }
        } else if matches!(kind, Some("github" | "gitlab")) && raw.split('/').count() == 2 {
            safe_name(raw)
        } else {
            None
        };
        self.repository = repository.filter(|s| !s.contains('@')).map(str::to_owned);
        self.origin = if repository.is_some() || matches!(kind, Some("git" | "github" | "gitlab")) {
            Origin::Git
        } else if matches!(kind, Some("local" | "path")) {
            Origin::Local
        } else if matches!(kind, Some("npm" | "registry")) {
            Origin::Registry
        } else {
            Origin::Other
        };
    }

    pub(super) fn lock(&mut self, project: &Project, lock: &Value, observed: Option<&DigestId>) {
        let Some(name) = self
            .path
            .strip_prefix(".agents/skills/")
            .filter(|s| !s.contains('/'))
        else {
            return;
        };
        let Some(entry) = lock.get("skills").and_then(|v| v.get(name)) else {
            return;
        };
        if let Some(source) = entry["source"].as_str() {
            self.set_origin(project, source, entry["sourceType"].as_str());
        }
        self.commit = entry["commit"].as_str().and_then(commit);
        self.lock_digest = entry["computedHash"]
            .as_str()
            .and_then(|s| DigestId::try_from(s.to_owned()).ok());
        self.lock_integrity = if lock["version"] == 2 {
            Integrity::check(self.lock_digest.as_ref(), observed)
        } else {
            Integrity::Unverified
        };
        if self.lock_digest.is_none() {
            self.lock_integrity = Integrity::Unverified;
        }
    }

    fn dependency(
        &mut self,
        kind: DependencyKind,
        name: &str,
        pin: Option<&str>,
        declared: Option<bool>,
    ) {
        if self.dependencies.len() >= 32 {
            self.partial = true;
            return;
        }
        let Some(label) = safe_name(name) else {
            self.partial = true;
            return;
        };
        self.dependencies.push(Dependency {
            name: label.to_owned(),
            kind,
            revision: pin.and_then(version).map(str::to_owned),
            declared,
        });
    }

    pub(super) fn manifests(
        &mut self,
        project: &Project,
        root: &Path,
        servers: &BTreeSet<ResourceId>,
    ) {
        for file in [
            "plugin.json",
            ".codex-plugin/plugin.json",
            ".claude-plugin/plugin.json",
            "package.json",
        ] {
            let result = json(&root.join(file));
            let Ok(body) = result else {
                self.partial |= !matches!(result, Err(Status::Missing));
                continue;
            };
            self.manifests.push(file);
            if self.origin == Origin::Missing {
                let repository = &body["repository"];
                if let Some(raw) = repository.as_str().or_else(|| repository["url"].as_str()) {
                    self.set_origin(project, raw, repository["type"].as_str());
                }
            }
            if self.version.is_none() {
                self.version = body["version"]
                    .as_str()
                    .and_then(version)
                    .map(str::to_owned);
            }
            if self.commit.is_none() {
                self.commit = body["gitHead"].as_str().and_then(commit);
            }
            let Some(deps) = body.get("dependencies") else {
                continue;
            };
            if file == "package.json" {
                let Some(items) = deps.as_object() else {
                    self.partial = true;
                    continue;
                };
                for (name, requirement) in items.iter().take(33) {
                    self.dependency(DependencyKind::Package, name, requirement.as_str(), None);
                }
            } else {
                let Some(items) = deps.as_array() else {
                    self.partial = true;
                    continue;
                };
                for entry in items.iter().take(33) {
                    let Some(name) = entry.as_str().or_else(|| entry["name"].as_str()) else {
                        self.partial = true;
                        continue;
                    };
                    self.dependency(
                        DependencyKind::Plugin,
                        name,
                        entry["version"].as_str(),
                        None,
                    );
                }
            }
        }
        let bytes = match read_small(&root.join("agents/openai.yaml"), 32 * 1024) {
            Ok(v) => v,
            Err(e) => {
                self.partial |= e.kind() != ErrorKind::NotFound;
                return;
            }
        };
        self.manifests.push("agents/openai.yaml");
        let Ok(yaml) = serde_yaml_ng::from_slice::<Value>(&bytes) else {
            self.partial = true;
            return;
        };
        let Some(deps) = yaml.get("dependencies") else {
            return;
        };
        let Some(rows) = deps["tools"].as_array() else {
            self.partial = true;
            return;
        };
        for row in rows.iter().take(33) {
            if row["type"] != "mcp" {
                self.partial = true;
                continue;
            }
            let Some(name) = row["value"].as_str().or_else(|| row["identifier"].as_str()) else {
                self.partial = true;
                continue;
            };
            let id = project.workspace.resource(&format!("mcp/v1/Codex/{name}"));
            self.dependency(
                DependencyKind::Mcp,
                id.as_str(),
                None,
                Some(servers.contains(&id)),
            );
        }
    }
}
