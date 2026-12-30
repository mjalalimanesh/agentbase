//! Portable profile format. Paths, free text, endpoints, commands, credentials
//! and local reference IDs have no fields here. Validate both authored drafts
//! and imports before computing revisions or returning a canonical document.
use super::Error;
use crate::{
    codex,
    health::credentials,
    json_file,
    model::DigestId,
    registry::Runtime,
    settings::{Key, Layer},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_BYTES: usize = 64 * 1024;
pub const MAX_ITEMS: usize = 48;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Team,
    Community,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Origin {
    pub kind: Kind,
    pub collection: String,
    pub release: u32,
    pub previous: Option<DigestId>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Family {
    Skill,
    Instruction,
    Hook,
    Mcp,
    Plugin,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Desired {
    On,
    Off,
    Unset,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "camelCase")]
pub enum Spec {
    Claude {
        layer: Layer,
        key: Key,
        desired: Desired,
    },
    Codex {
        key: codex::Field,
        value: codex::Value,
    },
    /// One explicit intent, with separate native semantics and targets.
    Hooks { enabled: bool },
    Resource {
        family: Family,
        revision: DigestId,
        agents: Vec<Runtime>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Item {
    pub slot: String,
    pub spec: Spec,
    pub requires: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Manifest {
    pub schema: u8,
    pub name: String,
    pub origin: Option<Origin>,
    pub items: Vec<Item>,
}

fn label(text: &str, max: usize) -> bool {
    let lower = text.to_ascii_lowercase();
    !text.is_empty()
        && text.len() <= max
        && text.as_bytes()[0].is_ascii_alphanumeric()
        && text.as_bytes()[text.len() - 1].is_ascii_alphanumeric()
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b" -".contains(&c))
        && !text.contains("  ")
        && !text.contains("--")
        && !text.split([' ', '-']).any(|s| s.len() > 24)
        && !credentials::detected(text)
        && ![
            "token ",
            "password ",
            "secret ",
            "api key ",
            "api-key ",
            "credential ",
            "private key",
            "token-",
            "password-",
            "secret-",
            "api-key-",
            "bearer ",
            "private-key",
            "xoxb-",
            "sk-proj-",
        ]
        .iter()
        .any(|s| lower.contains(s))
}

pub fn slot_valid(text: &str) -> bool {
    label(text, 32)
        && text.as_bytes()[0].is_ascii_lowercase()
        && text
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

impl Spec {
    pub fn applies(&self, runtime: Runtime) -> bool {
        match self {
            Self::Claude { .. } => runtime == Runtime::ClaudeCode,
            Self::Codex { .. } => runtime == Runtime::Codex,
            Self::Hooks { .. } => matches!(runtime, Runtime::ClaudeCode | Runtime::Codex),
            Self::Resource { agents, .. } => agents.contains(&runtime),
        }
    }
    pub fn valid_codex(key: codex::Field, value: codex::Value) -> bool {
        use codex::{Field::*, Value::*};
        matches!(
            (key, value),
            (Network | Hooks, Enabled | Disabled)
                | (Search, Cached | Live | Disabled)
                | (Approvals, OnRequest | Never)
        )
    }
    /// Reject competing recipes for a single physical field even when
    /// authored using a portable switch and a runtime-specific spelling.
    fn fields(&self) -> Result<Vec<String>, Error> {
        Ok(match self {
            Self::Claude {
                layer: Layer::User, ..
            } => return Err(Error::Unsupported),
            Self::Claude { layer, key, .. } => vec![format!("claude/{layer:?}/{key:?}")],
            Self::Codex { key, value } if Self::valid_codex(*key, *value) => {
                vec![format!("codex/{key:?}")]
            }
            Self::Codex { .. } => return Err(Error::Unsupported),
            Self::Hooks { .. } => vec![
                "codex/Hooks".to_owned(),
                "claude/Project/DisableAllHooks".to_owned(),
            ],
            Self::Resource { .. } => vec![],
        })
    }
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(Error::Size);
        }
        json_file::object(text).map_err(|_| Error::Format)?;
        let mut manifest: Self = serde_json::from_str(text).map_err(|_| Error::Format)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&mut self) -> Result<(), Error> {
        if self.schema != 1 {
            return Err(Error::Version);
        }
        if self.items.len() > MAX_ITEMS {
            return Err(Error::Size);
        }
        if !label(&self.name, 48) {
            return Err(Error::Name);
        }
        if let Some(origin) = &self.origin
            && (!label(&origin.collection, 48)
                || origin.release == 0
                || (origin.release == 1) != origin.previous.is_none())
        {
            return Err(Error::Origin);
        }
        self.items.sort_by(|a, b| a.slot.cmp(&b.slot));
        let mut names = BTreeSet::new();
        let mut fields = BTreeSet::new();
        for item in &mut self.items {
            if !slot_valid(&item.slot) {
                return Err(Error::Name);
            }
            if !names.insert(item.slot.clone()) {
                return Err(Error::Duplicate);
            }
            for key in item.spec.fields()? {
                if !fields.insert(key) {
                    return Err(Error::Duplicate);
                }
            }
            if let Spec::Resource { agents, .. } = &mut item.spec {
                agents.sort();
                if agents.is_empty() || agents.windows(2).any(|v| v[0] == v[1]) {
                    return Err(Error::Targets);
                }
            }
            item.requires.sort();
            if item.requires.len() > MAX_ITEMS || item.requires.windows(2).any(|w| w[0] == w[1]) {
                return Err(Error::Dependency);
            }
        }
        // A small bounded topological check catches missing, self and cyclic edges.
        let mut complete = BTreeSet::new();
        while complete.len() != self.items.len() {
            let n = complete.len();
            for item in &self.items {
                if item.requires.iter().all(|s| complete.contains(s)) {
                    complete.insert(item.slot.clone());
                }
            }
            if n == complete.len() {
                return Err(Error::Dependency);
            }
        }
        if self.document()?.len() > MAX_BYTES {
            return Err(Error::Size);
        }
        Ok(())
    }

    pub fn document(&self) -> Result<String, Error> {
        let mut text = serde_json::to_string_pretty(self).map_err(|_| Error::Format)?;
        text.push('\n');
        Ok(text)
    }

    pub fn revision(&self) -> Result<DigestId, Error> {
        Ok(DigestId::derive(&[
            b"profile/v1",
            self.document()?.as_bytes(),
        ]))
    }

    pub fn check_origin(&self, prior: Option<&Self>) -> Result<(), Error> {
        match (&self.origin, prior.and_then(|m| m.origin.as_ref())) {
            (None, None) => Ok(()),
            (Some(origin), None) if prior.is_none() && origin.release == 1 => Ok(()),
            (Some(next), Some(old))
                if next.kind == old.kind
                    && next.collection == old.collection
                    && Some(next.release) == old.release.checked_add(1)
                    && next.previous == prior.map(Manifest::revision).transpose()? =>
            {
                Ok(())
            }
            _ => Err(Error::Origin),
        }
    }

    pub fn compare(&self, prior: Option<&Self>) -> Vec<Difference> {
        let rows = |m: Option<&Self>| {
            m.into_iter()
                .flat_map(|m| m.items.iter())
                .map(|i| (i.slot.clone(), i.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        let previous = rows(prior);
        let current = rows(Some(self));
        previous
            .keys()
            .chain(current.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|slot| {
                let before = previous.get(slot);
                let after = current.get(slot);
                (before != after).then(|| Difference {
                    slot: slot.clone(),
                    before: before.cloned(),
                    after: after.cloned(),
                })
            })
            .collect()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub slot: String,
    pub before: Option<Item>,
    pub after: Option<Item>,
}
