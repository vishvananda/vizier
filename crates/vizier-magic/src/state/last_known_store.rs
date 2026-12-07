//! Immutable information snapshots with an index by exact object incarnation.

use std::collections::BTreeMap;
use std::ops::Deref;

use vizier_core::{ArenaError, DenseArena, ObjectId};

use super::{LastKnownId, LastKnownKey, LastKnownState};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct LastKnownStore {
    values: DenseArena<LastKnownKey, LastKnownState>,
    latest: BTreeMap<ObjectId, LastKnownId>,
    previous: Vec<Option<LastKnownId>>,
}

impl Deref for LastKnownStore {
    type Target = DenseArena<LastKnownKey, LastKnownState>;

    fn deref(&self) -> &Self::Target {
        &self.values
    }
}

impl From<DenseArena<LastKnownKey, LastKnownState>> for LastKnownStore {
    fn from(values: DenseArena<LastKnownKey, LastKnownState>) -> Self {
        let mut latest = BTreeMap::new();
        let previous = values
            .iter()
            .map(|(id, snapshot)| latest.insert(snapshot.object.id, id))
            .collect();
        Self {
            values,
            latest,
            previous,
        }
    }
}

impl LastKnownStore {
    pub(crate) fn record(&self) -> DenseArena<LastKnownKey, LastKnownState> {
        self.values.clone()
    }

    pub(crate) fn latest_for(&self, object: ObjectId) -> Option<LastKnownId> {
        self.latest.get(&object).copied()
    }

    pub(crate) fn insert(&mut self, value: LastKnownState) -> Result<LastKnownId, ArenaError> {
        let object = value.object.id;
        let id = self.values.insert(value)?;
        self.previous.push(self.latest.insert(object, id));
        Ok(id)
    }

    pub(crate) fn rollback_append(
        &mut self,
        id: LastKnownId,
    ) -> Result<LastKnownState, ArenaError> {
        let value = self.values.rollback_append(id)?;
        match self.previous.pop().expect("one index entry per snapshot") {
            Some(previous) => {
                self.latest.insert(value.object.id, previous);
            }
            None => {
                self.latest.remove(&value.object.id);
            }
        }
        Ok(value)
    }

    #[cfg(test)]
    pub(crate) fn edit(&mut self, id: LastKnownId, edit: impl FnOnce(&mut LastKnownState)) {
        edit(self.values.get_mut(id).expect("test snapshot"));
        // Test corruption may change identity, not only presentation fields.
        let values = std::mem::take(&mut self.values);
        *self = Self::from(values);
    }
}
