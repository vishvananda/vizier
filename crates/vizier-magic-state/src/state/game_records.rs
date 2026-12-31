//! Game-owned extension records with match-stable, append-only identities.

use vizier_core::{ArenaError, DenseArena};

use super::{
    ExtensionRecord, GameInstanceId, GameInstanceRecord, GameInstances, MagicState,
    MagicStateRecord, RecordId, RecordKey, RecordStatus, StateValidationError,
};

#[doc(hidden)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameRecordStore {
    pub entries: Vec<ExtensionRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecordLocation {
    game: GameInstanceId,
    position: usize,
}

#[doc(hidden)]
#[derive(Debug, Clone, Default, Eq)]
pub struct GameRecordDirectory {
    locations: Option<std::sync::Arc<DenseArena<RecordKey, RecordLocation>>>,
}

impl PartialEq for GameRecordDirectory {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        match (&self.locations, &other.locations) {
            (None, None) => true,
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b) || *a == *b,
            (Some(arena), None) | (None, Some(arena)) => arena.is_empty(),
        }
    }
}

impl GameRecordDirectory {
    #[inline]
    fn get(&self, id: RecordId) -> Option<&RecordLocation> {
        self.locations.as_deref()?.get(id)
    }

    #[inline]
    fn len(&self) -> usize {
        self.locations.as_deref().map_or(0, DenseArena::len)
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    fn insert(&mut self, location: RecordLocation) -> Result<RecordId, ArenaError> {
        std::sync::Arc::make_mut(
            self.locations
                .get_or_insert_with(|| std::sync::Arc::new(DenseArena::new())),
        )
        .insert(location)
    }
}

#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct GameRecords<'a> {
    instances: &'a GameInstances,
    directory: &'a GameRecordDirectory,
}

impl<'a> GameRecords<'a> {
    pub(super) fn live_in_game(
        self,
        game: GameInstanceId,
        id: RecordId,
    ) -> Option<&'a ExtensionRecord> {
        if self.directory.get(id)?.game != game {
            return None;
        }
        self.get(id)
            .filter(|record| record.status == RecordStatus::Live)
    }

    #[must_use]
    #[inline]
    pub fn get(self, id: RecordId) -> Option<&'a ExtensionRecord> {
        let location = self.directory.get(id)?;
        let record = self
            .instances
            .record_payloads(location.game)?
            .entries
            .get(location.position)?;
        (record.id == id && record.game == location.game).then_some(record)
    }

    /// Traverses records in their original flat encoding order.
    ///
    /// # Panics
    /// Panics if an unchecked serialization adapter contains a corrupt directory.
    /// Domain validation checks this mapping before traversing record values.
    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn iter(self) -> impl Iterator<Item = (RecordId, &'a ExtensionRecord)> {
        let rows = self
            .directory
            .locations
            .as_deref()
            .into_iter()
            .flat_map(DenseArena::iter)
            .map(move |(id, _)| (id, self.get(id).expect("validated record directory")));
        #[cfg(feature = "scan-profiling")]
        let rows = super::scan_profile::track(
            rows,
            "records",
            super::scan_profile::Scope::Match,
            super::scan_profile::Rows::Record,
        );
        rows
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn values(self) -> impl Iterator<Item = &'a ExtensionRecord> {
        self.iter().map(|(_, record)| record)
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn in_game(self, game: GameInstanceId) -> impl Iterator<Item = &'a ExtensionRecord> {
        let rows = self
            .instances
            .runtime(game)
            .into_iter()
            .flat_map(|runtime| runtime.records.entries.iter());
        #[cfg(feature = "scan-profiling")]
        let rows = super::scan_profile::track(
            rows,
            "records",
            super::scan_profile::Scope::Game(game.index()),
            super::scan_profile::Rows::Record,
        );
        rows.filter(|record| record.status == RecordStatus::Live)
    }

    #[must_use]
    #[inline]
    pub fn len(self) -> usize {
        self.directory.len()
    }

    #[must_use]
    #[inline]
    pub fn is_empty(self) -> bool {
        self.directory.is_empty()
    }

    pub(super) fn validate(self) -> Result<(), StateValidationError> {
        let mut count = 0;
        for instance in self.instances.records().values() {
            let records = self.instances.record_payloads(instance.id()).expect("game");
            let mut previous = None;
            for (position, record) in records.entries.iter().enumerate() {
                if record.game != instance.id()
                    || previous.is_some_and(|id| id >= record.id)
                    || self.directory.get(record.id)
                        != Some(&RecordLocation {
                            game: record.game,
                            position,
                        })
                    || matches!(instance, GameInstanceRecord::Retired(_))
                        && record.status == RecordStatus::Live
                {
                    return Err(StateValidationError::InvalidRecordOwner);
                }
                previous = Some(record.id);
                count += 1;
            }
        }
        if count != self.len() {
            return Err(StateValidationError::InvalidRecordValue);
        }
        Ok(())
    }
}

#[doc(hidden)]
pub struct GameRecordsMut<'a> {
    instances: &'a mut GameInstances,
    directory: &'a mut GameRecordDirectory,
}

impl<'a> GameRecordsMut<'a> {
    #[must_use]
    #[inline]
    pub fn get_mut(self, id: RecordId) -> Option<&'a mut ExtensionRecord> {
        let location = self.directory.get(id)?;
        let record = self
            .instances
            .runtime_mut(location.game)?
            .records
            .entries
            .get_mut(location.position)?;
        (record.id == id && record.game == location.game).then_some(record)
    }

    /// Appends a record to a live game without reusing a historical identity.
    ///
    /// # Errors
    /// Rejects exhausted IDs, mismatched identity or an absent/retired game.
    pub fn insert_with(
        self,
        make: impl FnOnce(RecordId) -> ExtensionRecord,
    ) -> Result<RecordId, ArenaError> {
        let id = RecordId::from_index(
            self.directory
                .len()
                .try_into()
                .map_err(|_| ArenaError::CapacityExceeded)?,
        );
        let record = make(id);
        if record.id != id {
            return Err(ArenaError::InvalidSnapshot("record identity mismatch"));
        }
        let runtime = self
            .instances
            .runtime_mut(record.game)
            .ok_or(ArenaError::StaleId)?;
        self.directory.insert(RecordLocation {
            game: record.game,
            position: runtime.records.entries.len(),
        })?;
        runtime.records.entries.push(record);
        Ok(id)
    }
}

macro_rules! accessors {
    ($state:ty) => {
        impl $state {
            #[doc(hidden)]
            #[must_use]
            #[inline]
            pub fn records(&self) -> GameRecords<'_> {
                GameRecords {
                    instances: &self.instances,
                    directory: &self.record_directory,
                }
            }

            #[doc(hidden)]
            #[must_use]
            #[inline]
            pub fn records_mut(&mut self) -> GameRecordsMut<'_> {
                GameRecordsMut {
                    instances: &mut self.instances,
                    directory: &mut self.record_directory,
                }
            }
        }
    };
}

accessors!(MagicState);
accessors!(MagicStateRecord);

impl GameInstances {
    fn record_payloads(&self, game: GameInstanceId) -> Option<&GameRecordStore> {
        match self.record(game)? {
            GameInstanceRecord::Live(runtime) => Some(&runtime.records),
            GameInstanceRecord::Retired(history) => Some(&history.record_payloads),
        }
    }

    /// Loads the existing flat record encoding into its declared lifetime scopes.
    ///
    /// # Errors
    /// Rejects nonempty destinations, unknown games, malformed IDs and live
    /// records attached to retired games. Discard the adapter on failure.
    #[doc(hidden)]
    pub fn load_records(
        &mut self,
        records: Vec<ExtensionRecord>,
    ) -> Result<GameRecordDirectory, ArenaError> {
        if self.records().values().iter().any(|instance| {
            self.record_payloads(instance.id())
                .is_some_and(|store| !store.entries.is_empty())
        }) {
            return Err(ArenaError::InvalidSnapshot("nonempty record destination"));
        }
        let mut directory = GameRecordDirectory::default();
        for record in records {
            if usize::try_from(record.id.index()).ok() != Some(directory.len()) {
                return Err(ArenaError::InvalidSnapshot("record identity mismatch"));
            }
            let store = match self.record_mut(record.game).ok_or(ArenaError::StaleId)? {
                GameInstanceRecord::Live(runtime) => &mut runtime.records,
                GameInstanceRecord::Retired(history)
                    if matches!(record.status, RecordStatus::Tombstone { .. }) =>
                {
                    &mut history.record_payloads
                }
                GameInstanceRecord::Retired(_) => {
                    return Err(ArenaError::InvalidSnapshot("live record in retired game"));
                }
            };
            directory.insert(RecordLocation {
                game: record.game,
                position: store.entries.len(),
            })?;
            store.entries.push(record);
        }
        Ok(directory)
    }
}
