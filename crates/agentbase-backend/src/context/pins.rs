//! A pin is a private, user-reviewed local observation. No authorization or
//! verification of the upstream publisher is implied.
use crate::{
    model::{DigestId, ResourceId},
    storage::{Store, StoreError},
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Pin {
    pub digest: DigestId,
    pub observed_at: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Change {
    pub reference: ResourceId,
    pub previous: Option<Pin>,
    pub approved: Option<DigestId>,
}

fn parse(digest: String, observed_at: u64) -> Result<Pin, StoreError> {
    Ok(Pin {
        digest: DigestId::try_from(digest).map_err(|_| StoreError::Schema)?,
        observed_at,
    })
}

impl Store {
    pub fn pins(&self) -> Result<BTreeMap<ResourceId, Pin>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT reference,digest,observed_at FROM bundle_pins")?;
        let mut rows = stmt.query([])?;
        let mut items = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let id =
                ResourceId::try_from(row.get::<_, String>(0)?).map_err(|_| StoreError::Schema)?;
            items.insert(id, parse(row.get(1)?, row.get(2)?)?);
        }
        Ok(items)
    }

    pub fn update_pin(
        &mut self,
        request: &Change,
        report: &super::Report,
    ) -> Result<(), StoreError> {
        if report.workspace != self.workspace {
            return Err(StoreError::WrongWorkspace);
        }
        if let Some(reviewed) = &request.approved {
            let Some(item) = report.bundles.iter().find(|b| b.id == request.reference) else {
                return Err(StoreError::Missing);
            };
            if item.digest.as_ref() != Some(reviewed) {
                return Err(StoreError::Conflict);
            }
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let key = request.reference.as_str();
        let previous: Option<(String, u64)> = tx
            .query_row(
                "SELECT digest,observed_at FROM bundle_pins WHERE reference=?1",
                [key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let previous = previous.map(|(s, t)| parse(s, t)).transpose()?;
        if request.previous != previous
            || request.approved.as_ref() == previous.as_ref().map(|p| &p.digest)
        {
            return Err(StoreError::Conflict);
        }
        if let Some(digest) = &request.approved {
            if previous.is_none()
                && tx.query_row("SELECT COUNT(*) FROM bundle_pins", [], |r| {
                    r.get::<_, i64>(0)
                })? >= 256
            {
                return Err(StoreError::Limit);
            }
            tx.execute("INSERT INTO bundle_pins(reference,digest,observed_at) VALUES (?1,?2,?3)
                ON CONFLICT(reference) DO UPDATE SET digest=excluded.digest, observed_at=excluded.observed_at",
                params![key,digest.as_str(),report.observed_at])?;
        } else {
            tx.execute("DELETE FROM bundle_pins WHERE reference=?1", [key])?;
        }
        tx.commit()?;
        Ok(())
    }
}
