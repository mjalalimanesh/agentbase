//! Typed local identities. Hashes are for joining observations, never access grants.

use crate::registry::Runtime;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

fn fingerprint(domain: &str, parts: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    hash.update(domain.as_bytes());
    for part in parts {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    format!("{:x}", hash.finalize())
}

macro_rules! identity {
    ($name:ident, $domain:literal) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);

        impl TryFrom<String> for $name {
            type Error = &'static str;
            fn try_from(value: String) -> Result<Self, Self::Error> {
                if value.len() == 64
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
                {
                    Ok(Self(value))
                } else {
                    Err("Invalid local identifier")
                }
            }
        }

        impl $name {
            pub(crate) fn derive(parts: &[&[u8]]) -> Self {
                Self(fingerprint($domain, parts))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

identity!(ProjectId, "project/v1");
identity!(WorktreeId, "worktree/v1");
identity!(ResourceId, "resource/v1");
identity!(RevisionId, "revision/v1");
identity!(SessionId, "session/v1");
identity!(ContentId, "content/v1");
identity!(DigestId, "digest/v1");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub project_id: ProjectId,
    pub worktree_id: Option<WorktreeId>,
}

impl Workspace {
    /// Use only verified canonical paths. A project does not imply a Git checkout.
    pub fn new(project_root: &Path, worktree: Option<&Path>) -> Self {
        let project_id = ProjectId::derive(&[project_root.as_os_str().as_encoded_bytes()]);
        let worktree_id = worktree.map(|root| {
            WorktreeId::derive(&[
                project_id.as_str().as_bytes(),
                root.as_os_str().as_encoded_bytes(),
            ])
        });
        Self {
            project_id,
            worktree_id,
        }
    }

    pub fn content_id(&self, bytes: &[u8]) -> ContentId {
        ContentId::derive(&[self.project_id.as_str().as_bytes(), bytes])
    }

    pub fn resource(&self, canonical_source: &str) -> ResourceId {
        ResourceId::derive(&[
            self.project_id.as_str().as_bytes(),
            self.worktree_id
                .as_ref()
                .map_or("", WorktreeId::as_str)
                .as_bytes(),
            canonical_source.as_bytes(),
        ])
    }
}

impl ResourceId {
    pub fn revision(&self, contents: &[u8]) -> RevisionId {
        RevisionId::derive(&[self.as_str().as_bytes(), contents])
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: SessionId,
    pub runtime: Runtime,
    pub workspace: Workspace,
    pub parent_id: Option<SessionId>,
}

impl Session {
    /// A single-delivery hook and a continuously sequenced pipe are independent
    /// sources. Joining their events by a raw session ID would merge two clocks.
    pub(crate) fn claude_hook(workspace: Workspace, native_id: &str, agent: Option<&str>) -> Self {
        let root = Self::new(Runtime::ClaudeCode, workspace, native_id);
        let id = SessionId::derive(&[b"claude-hook/v1", root.id.as_str().as_bytes()]);
        let mut session = Self { id, ..root };
        if let Some(agent) = agent {
            let child = SessionId::derive(&[
                b"claude-subagent/v1",
                session.id.as_str().as_bytes(),
                agent.as_bytes(),
            ]);
            session.parent_id = Some(std::mem::replace(&mut session.id, child));
        }
        session
    }

    pub fn new(runtime: Runtime, workspace: Workspace, native_id: &str) -> Self {
        let id = SessionId::derive(&[
            &serde_json::to_vec(&runtime).expect("runtime ID"),
            workspace.project_id.as_str().as_bytes(),
            workspace
                .worktree_id
                .as_ref()
                .map_or("", WorktreeId::as_str)
                .as_bytes(),
            native_id.as_bytes(),
        ]);
        Self {
            id,
            runtime,
            workspace,
            parent_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Consumer {
    pub runtime: Runtime,
    /// Preferred path for this consumer, even when other aliases were found.
    pub path: String,
    pub shared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    pub id: ResourceId,
    pub revision: RevisionId,
    /// Canonical, workspace-relative file. Never a path supplied by a browser.
    pub source: String,
    pub consumers: Vec<Consumer>,
}

impl Resource {
    pub fn new(workspace: &Workspace, source: String, bytes: &[u8]) -> Self {
        let id = workspace.resource(&source);
        let revision = id.revision(bytes);
        Self {
            id,
            revision,
            source,
            consumers: Vec::new(),
        }
    }

    pub fn add_consumer(&mut self, consumer: Consumer) {
        if let Some(existing) = self
            .consumers
            .iter_mut()
            .find(|c| c.runtime == consumer.runtime)
        {
            if (consumer.shared, &consumer.path) < (existing.shared, &existing.path) {
                *existing = consumer;
            }
        } else {
            self.consumers.push(consumer);
            self.consumers.sort_by_key(|c| c.runtime);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Runtime::{Codex, Pi};

    #[test]
    fn one_resource_has_two_consumers_and_distinct_revisions() {
        let workspace = Workspace::new(Path::new("/project"), None);
        let path = ".agents/skills/shared/SKILL.md";
        let mut skill = Resource::new(&workspace, path.into(), b"v1");
        for runtime in [Codex, Pi, Codex] {
            skill.add_consumer(Consumer {
                runtime,
                path: path.into(),
                shared: true,
            });
        }
        assert_eq!(skill.consumers.len(), 2);
        let changed = Resource::new(&workspace, path.into(), b"v2");
        assert_eq!(skill.id, changed.id);
        assert_ne!(skill.revision, changed.revision);
        assert_ne!(
            skill.id,
            Workspace::new(Path::new("/other"), None).resource(path)
        );
    }

    #[test]
    fn a_session_is_scoped_to_runtime_project_and_worktree() {
        let first = Workspace::new(Path::new("/project"), Some(Path::new("/first")));
        let second = Workspace::new(Path::new("/project"), Some(Path::new("/second")));
        assert_eq!(first.project_id, second.project_id);
        assert_ne!(first.worktree_id, second.worktree_id);
        let session = Session::new(Codex, first.clone(), "1");
        assert_ne!(session.id, Session::new(Pi, first, "1").id);
        assert_ne!(session.id, Session::new(Codex, second, "1").id);
        assert!(session.parent_id.is_none());
    }
}
