//! Join only retained records that form one continuous, unambiguous observation.
use super::{Entry, Kind};
use crate::model::ResourceId;
use std::collections::BTreeMap;

pub(crate) fn continues(previous: Option<&Entry>, row: &Entry) -> bool {
    previous.is_some_and(|prev| {
        !row.conflict
            && !prev.conflict
            && prev.generation == row.generation
            && prev.event.source_id == row.event.source_id
            && prev.event.session.id == row.event.session.id
            && prev.event.sequence.checked_add(1) == Some(row.event.sequence)
            && !matches!(
                prev.event.kind,
                Kind::Gap | Kind::Disconnected | Kind::Ended
            )
            && !matches!(
                row.event.kind,
                Kind::Gap | Kind::Disconnected | Kind::Started | Kind::TurnStarted
            )
    })
}

#[derive(Default)]
pub(crate) struct Invocations<'a> {
    previous: Option<&'a Entry>,
    pending: BTreeMap<&'a ResourceId, Option<&'a Entry>>,
}

impl<'a> Invocations<'a> {
    /// Feed one session in source order. Duplicate open IDs invalidate both
    /// candidates. A result consumes a pending ID even on a category mismatch.
    pub(crate) fn observe(&mut self, row: &'a Entry) -> Option<&'a Entry> {
        if !continues(self.previous, row) {
            self.pending.clear();
        }
        self.previous = Some(row);
        if row.conflict {
            return None;
        }
        let id = row.event.invocation_id.as_ref()?;
        match row.event.kind {
            Kind::ToolStarted => {
                self.pending
                    .entry(id)
                    .and_modify(|item| *item = None)
                    .or_insert(Some(row));
                None
            }
            Kind::ToolResult | Kind::FileChange => {
                self.pending.remove(id).flatten().filter(|start| {
                    start.event.tool.is_some() && start.event.tool == row.event.tool
                })
            }
            _ => None,
        }
    }
}
