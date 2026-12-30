//! Three-way undo for one changed component. Require the current component to
//! equal what AgentBase wrote. Copy only the old component into the live text.
//! A hook section is an indivisible unit because array positions can move.
use super::{Backup, Delta, EditError, ResourceId, RevisionId};
use crate::{codex, json_file};
use jsonc_parser::common::Ranged;
use std::ops::Range;

fn toml_range(text: &str, key: codex::Field) -> Result<Range<usize>, EditError> {
    let doc = toml_edit::Document::parse(text).map_err(|_| EditError::Unsupported)?;
    key.find(doc.as_item())
        .ok()
        .flatten()
        .and_then(|v| v.span())
        .ok_or(EditError::Diverged)
}

fn json_name(delta: &Delta) -> Result<&'static str, EditError> {
    match delta {
        Delta::Setting { key, .. } => Ok(key.spelling()),
        Delta::Hook { .. } => Ok("hooks"),
        _ => Err(EditError::Unsupported),
    }
}

pub(super) fn stamp(
    text: &str,
    delta: &Delta,
    resource: &ResourceId,
) -> Result<RevisionId, EditError> {
    let part = if let Delta::Codex { key, .. } = delta {
        Some(&text[toml_range(text, *key)?])
    } else {
        let root = json_file::object(text).map_err(|_| EditError::Unsupported)?;
        root.get(json_name(delta)?)
            .map(|prop| &text[prop.start()..prop.end()])
    };
    Ok(resource.revision(&serde_json::to_vec(&part).map_err(|_| EditError::Io)?))
}

pub(super) fn undo(
    current: &str,
    backup: &Backup,
    resource: &ResourceId,
) -> Result<String, EditError> {
    undo_component(
        current,
        &backup.original,
        &backup.info.delta,
        resource,
        backup.component_after.as_ref(),
    )
}

pub(super) fn undo_component(
    current: &str,
    original: &str,
    delta: &Delta,
    resource: &ResourceId,
    expected: Option<&RevisionId>,
) -> Result<String, EditError> {
    if expected != Some(&stamp(current, delta, resource)?) {
        return Err(EditError::Diverged);
    }
    let mut output = current.to_owned();
    if let Delta::Codex { key, .. } = delta {
        output.replace_range(
            toml_range(current, *key)?,
            &original[toml_range(original, *key)?],
        );
    } else {
        let name = json_name(delta)?;
        let prior = json_file::object(original).map_err(|_| EditError::Backup)?;
        let live = json_file::object(current).map_err(|_| EditError::Unsupported)?;
        let prior = prior.get(name).map(|p| &original[p.start()..p.end()]);
        match (live.get(name), prior) {
            (Some(p), Some(previous)) => output.replace_range(p.start()..p.end(), previous),
            (Some(_), None) => {
                let pos = live
                    .properties
                    .iter()
                    .position(|p| p.name.as_str() == name)
                    .ok_or(EditError::Diverged)?;
                output = json_file::remove(current, &live.properties, pos, live.end())
                    .map_err(|_| EditError::Unsupported)?;
            }
            (None, Some(previous)) => {
                let comma = if live.properties.is_empty() { "" } else { "," };
                output.insert_str(live.start() + 1, &format!("{previous}{comma}"));
            }
            (None, None) => return Err(EditError::NoChange),
        }
    }
    if output == current || stamp(original, delta, resource)? != stamp(&output, delta, resource)? {
        return Err(EditError::Diverged);
    }
    Ok(output)
}
