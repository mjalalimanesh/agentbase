use crate::model::{ResourceId, Workspace};
use crate::traces::{Format, TraceError};
use std::collections::BTreeMap;

pub(super) struct Ids<'a> {
    pub workspace: &'a Workspace,
    pub trace: ResourceId,
    pub aliases: BTreeMap<String, (Format, ResourceId)>,
}

pub(super) fn key(value: &str) -> Result<&str, TraceError> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.:".contains(&c))
    {
        return Err(TraceError::Identifier);
    }
    Ok(value)
}

fn hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value.bytes().all(|b| b.is_ascii_hexdigit())
        && value.bytes().any(|b| b != b'0')
}

fn native(format: Format, value: &str, trace: bool) -> Result<String, TraceError> {
    let value = key(value)?;
    match format {
        Format::Agentbase => Ok(value.to_owned()),
        Format::AgentsSdk
            if value
                .strip_prefix(if trace { "trace_" } else { "span_" })
                .is_some_and(|v| !v.is_empty()) =>
        {
            Ok(value.to_owned())
        }
        Format::Otlp if hex(value, if trace { 32 } else { 16 }) => Ok(value.to_ascii_lowercase()),
        Format::LangSmith
            if value.len() == 36
                && [8, 13, 18, 23]
                    .into_iter()
                    .all(|n| value.as_bytes()[n] == b'-')
                && hex(&value.replace('-', ""), 32) =>
        {
            Ok(value.to_ascii_lowercase())
        }
        _ => Err(TraceError::Identifier),
    }
}

impl<'a> Ids<'a> {
    pub fn new(workspace: &'a Workspace, name: &str) -> Result<Self, TraceError> {
        Ok(Self {
            workspace,
            trace: workspace.resource(&format!("trace/v1/{}", key(name)?)),
            aliases: BTreeMap::new(),
        })
    }

    pub fn scoped(&self, kind: &str, value: &str) -> ResourceId {
        self.workspace
            .resource(&format!("trace/v1/{}/{kind}/{value}", self.trace.as_str()))
    }

    pub fn identified(&self, kind: &str, value: &str) -> Result<ResourceId, TraceError> {
        Ok(self.scoped(kind, key(value)?))
    }

    pub fn source(&self, format: Format, trace: &str) -> Result<ResourceId, TraceError> {
        Ok(self.scoped(
            "source",
            &format!("{format:?}/{}", native(format, trace, true)?),
        ))
    }

    pub fn span(&self, source: &(Format, ResourceId), raw: &str) -> Result<ResourceId, TraceError> {
        Ok(self.scoped(
            "span",
            &format!("{}/{}", source.1.as_str(), native(source.0, raw, false)?),
        ))
    }

    pub fn reference(&self, token: &str) -> Result<ResourceId, TraceError> {
        let (alias, raw) = token.split_once('/').ok_or(TraceError::Reference)?;
        self.span(self.aliases.get(alias).ok_or(TraceError::Reference)?, raw)
    }
}
