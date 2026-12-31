//! Game-owned payloads backed by the existing match-level ID allocator.

use std::sync::{Arc, OnceLock};

use vizier_core::{ArenaError, EntityId};

use super::GameInstanceId;

#[path = "game_entity_payloads.rs"]
mod payloads;
use payloads::Payloads;

const RECENT_CHANGES: usize = 32;

#[path = "game_entity_directory.rs"]
mod directory;
pub use directory::{GameEntityDirectory, GameEntityLocation};

#[derive(Debug, Clone)]
pub struct GameEntityStore<K: Ord, T> {
    game: GameInstanceId,
    entries: Payloads<(EntityId<K>, T)>,
    /// Lazy canonical ID order built only when ordered iteration is requested
    /// and shared across forks until this store mutates.
    order: OnceLock<Arc<Vec<usize>>>,
    /// True while every stored entry was appended in strictly ascending ID order.
    ascending: bool,
    /// Local cache version, excluded from equality and serialization.
    mutation: u64,
    recent_changes: Option<Arc<[Option<EntityId<K>>; RECENT_CHANGES]>>,
    /// Separate version for static-source / battlefield-flag caches so pure
    /// tap/attack and combat-block history writes never force index refreshes.
    static_mutation: u64,
    recent_static_changes: Option<Arc<[Option<EntityId<K>>; RECENT_CHANGES]>>,
}

impl<K: Ord, T: PartialEq> PartialEq for GameEntityStore<K, T> {
    fn eq(&self, other: &Self) -> bool {
        self.game == other.game && self.iter().eq(other.iter())
    }
}

impl<K: Ord, T: Eq> Eq for GameEntityStore<K, T> {}

impl<K: Ord, T> GameEntityStore<K, T> {
    #[inline]
    pub fn new(game: GameInstanceId) -> Self {
        Self {
            game,
            entries: Payloads::new(),
            order: OnceLock::new(),
            ascending: true,
            mutation: 0,
            recent_changes: None,
            static_mutation: 0,
            recent_static_changes: None,
        }
    }

    #[inline]
    pub const fn mutation(&self) -> u64 {
        self.mutation
    }

    #[inline]
    pub const fn static_mutation(&self) -> u64 {
        self.static_mutation
    }

    /// The changed identities when the complete interval still fits in the
    /// bounded log. A caller with an older index must rebuild it in full.
    #[inline]
    pub fn changes_since(&self, version: u64) -> Option<impl Iterator<Item = EntityId<K>> + '_> {
        let count = self.mutation.checked_sub(version)?;
        let retained = u64::try_from(RECENT_CHANGES).expect("small change log");
        if count > retained {
            return None;
        }
        let log = self.recent_changes.as_deref();
        Some((version..self.mutation).filter_map(move |version| {
            log?[usize::try_from(version % retained).expect("change slot")]
        }))
    }

    /// The static-source-relevant changed identities since `version`.
    #[inline]
    pub fn static_changes_since(
        &self,
        version: u64,
    ) -> Option<impl Iterator<Item = EntityId<K>> + '_> {
        let count = self.static_mutation.checked_sub(version)?;
        let retained = u64::try_from(RECENT_CHANGES).expect("small change log");
        if count > retained {
            return None;
        }
        let log = self.recent_static_changes.as_deref();
        Some((version..self.static_mutation).filter_map(move |version| {
            log?[usize::try_from(version % retained).expect("change slot")]
        }))
    }

    fn changed_markers_only(&mut self, id: EntityId<K>) {
        let slot = usize::try_from(
            self.mutation % u64::try_from(RECENT_CHANGES).expect("small change log"),
        )
        .expect("change slot");
        self.mutation = self
            .mutation
            .checked_add(1)
            .expect("entity mutation version");
        let log = self
            .recent_changes
            .get_or_insert_with(|| Arc::new([None; RECENT_CHANGES]));
        Arc::make_mut(log)[slot] = Some(id);
    }

    fn changed(&mut self, id: EntityId<K>) {
        self.changed_markers_only(id);
        let slot = usize::try_from(
            self.static_mutation % u64::try_from(RECENT_CHANGES).expect("small change log"),
        )
        .expect("change slot");
        self.static_mutation = self
            .static_mutation
            .checked_add(1)
            .expect("entity static mutation version");
        let log = self
            .recent_static_changes
            .get_or_insert_with(|| Arc::new([None; RECENT_CHANGES]));
        Arc::make_mut(log)[slot] = Some(id);
    }

    #[inline]
    pub fn get(&self, directory: &GameEntityDirectory<K>, id: EntityId<K>) -> Option<&T> {
        self.get_at(id, *directory.get(id)?)
    }

    #[inline]
    pub fn get_at(&self, id: EntityId<K>, location: GameEntityLocation) -> Option<&T> {
        if location.game != self.game {
            return None;
        }
        let (stored, value) = self.entries.get(location.position)?;
        (*stored == id).then_some(value)
    }

    #[inline]
    pub fn get_at_mut(&mut self, id: EntityId<K>, location: GameEntityLocation) -> Option<&mut T>
    where
        T: Clone,
    {
        if location.game != self.game {
            return None;
        }
        self.changed(id);
        let (stored, value) = self.entries.get_mut(location.position)?;
        (*stored == id).then_some(value)
    }

    /// Mutates a payload whose change only affects marker indexes (e.g. pure
    /// combat-block history designations) and cannot affect static sources.
    #[inline]
    pub fn get_at_mut_markers_only(
        &mut self,
        id: EntityId<K>,
        location: GameEntityLocation,
    ) -> Option<&mut T>
    where
        T: Clone,
    {
        if location.game != self.game {
            return None;
        }
        self.changed_markers_only(id);
        let (stored, value) = self.entries.get_mut(location.position)?;
        (*stored == id).then_some(value)
    }

    /// Mutates a payload whose change affects neither marker nor static-source
    /// indexes (e.g. pure tap/untap/attacker-turn updates).
    #[inline]
    pub fn get_at_mut_unchanged(
        &mut self,
        id: EntityId<K>,
        location: GameEntityLocation,
    ) -> Option<&mut T>
    where
        T: Clone,
    {
        if location.game != self.game {
            return None;
        }
        let (stored, value) = self.entries.get_mut(location.position)?;
        (*stored == id).then_some(value)
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (EntityId<K>, &T)> {
        let rows = self.iter_rows();
        #[cfg(feature = "scan-profiling")]
        let rows = super::scan_profile::track(
            rows,
            std::any::type_name::<K>(),
            super::scan_profile::Scope::Game(self.game.index()),
            super::scan_profile::Rows::Entity,
        );
        rows
    }

    /// Visits payloads sequentially in dense chunk order without building or
    /// sorting the canonical ID index. Callers that need deterministic order
    /// must sort their own filtered outputs.
    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn iter_unordered(&self) -> impl Iterator<Item = (EntityId<K>, &T)> {
        let rows = self.entries.iter().map(|(id, value)| (*id, value));
        #[cfg(feature = "scan-profiling")]
        let rows = super::scan_profile::track(
            rows,
            std::any::type_name::<K>(),
            super::scan_profile::Scope::Game(self.game.index()),
            super::scan_profile::Rows::Entity,
        );
        rows
    }

    /// Raw rows for adapters that attribute the traversal before a deferred closure.
    pub fn iter_rows(&self) -> impl Iterator<Item = (EntityId<K>, &T)> {
        let slice: &[usize] = if self.entries.is_empty() {
            &[]
        } else {
            self.order
                .get_or_init(|| {
                    let mut indices: Vec<usize> = (0..self.entries.len()).collect();
                    if !self.ascending {
                        indices.sort_unstable_by_key(|&position| self.entries[position].0);
                    }
                    Arc::new(indices)
                })
                .as_slice()
        };
        slice.iter().map(|position| {
            let (id, value) = &self.entries[*position];
            (*id, value)
        })
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn push_unchecked(&mut self, id: EntityId<K>, value: T) -> usize
    where
        T: Clone,
    {
        if self.ascending && self.entries.last().is_some_and(|(last, _)| *last >= id) {
            self.ascending = false;
        }
        self.order.take();
        self.changed(id);
        let position = self.entries.len();
        self.entries.push((id, value));
        position
    }

    #[inline]
    pub fn insert_with(
        &mut self,
        directory: &mut GameEntityDirectory<K>,
        make_value: impl FnOnce(EntityId<K>) -> T,
    ) -> Result<EntityId<K>, ArenaError>
    where
        T: Clone,
    {
        let id = directory.insert(GameEntityLocation {
            game: self.game,
            position: self.entries.len(),
        })?;
        self.push_unchecked(id, make_value(id));
        Ok(id)
    }

    #[inline]
    pub fn remove(
        &mut self,
        directory: &mut GameEntityDirectory<K>,
        id: EntityId<K>,
    ) -> Result<T, ArenaError>
    where
        T: Clone,
    {
        if self.get(directory, id).is_none() {
            return Err(ArenaError::StaleId);
        }
        let location = directory.remove(id)?;
        Ok(self.remove_payload(directory, id, location.position))
    }

    #[inline]
    pub fn remove_discard(
        &mut self,
        directory: &mut GameEntityDirectory<K>,
        id: EntityId<K>,
    ) -> Result<(), ArenaError>
    where
        T: Clone,
    {
        if self.get(directory, id).is_none() {
            return Err(ArenaError::StaleId);
        }
        let location = directory.remove(id)?;
        self.remove_payload_discard(directory, id, location.position);
        Ok(())
    }

    #[inline]
    pub fn rollback_insert(
        &mut self,
        directory: &mut GameEntityDirectory<K>,
        id: EntityId<K>,
    ) -> Result<T, ArenaError>
    where
        T: Clone,
    {
        if self.get(directory, id).is_none() {
            return Err(ArenaError::StaleId);
        }
        let location = directory.rollback_insert(id)?;
        Ok(self.remove_payload(directory, id, location.position))
    }

    pub fn rollback_remove(
        &mut self,
        directory: &mut GameEntityDirectory<K>,
        id: EntityId<K>,
        value: T,
    ) -> Result<(), ArenaError>
    where
        T: Clone,
    {
        if directory.get(id).is_some() {
            return Err(ArenaError::StaleId);
        }
        directory.rollback_remove(
            id,
            GameEntityLocation {
                game: self.game,
                position: self.entries.len(),
            },
        )?;
        self.push_unchecked(id, value);
        Ok(())
    }

    /// The snapshot adapter validates the directory after loading all stores.
    #[inline]
    pub fn load(&mut self, id: EntityId<K>, value: T) -> Result<usize, ArenaError>
    where
        T: Clone,
    {
        let strictly_greater =
            self.ascending && self.entries.last().is_none_or(|(last, _)| *last < id);
        if !strictly_greater && self.entries.iter().any(|(existing, _)| *existing == id) {
            return Err(ArenaError::InvalidSnapshot("duplicate game-owned entity"));
        }
        Ok(self.push_unchecked(id, value))
    }

    fn remove_payload(
        &mut self,
        directory: &mut GameEntityDirectory<K>,
        id: EntityId<K>,
        position: usize,
    ) -> T
    where
        T: Clone,
    {
        self.changed(id);
        self.order.take();
        let moved_id = (position + 1 != self.entries.len())
            .then(|| self.entries.last().expect("occupied store").0);
        let (_, value) = self.entries.swap_remove(position);
        if let Some(moved_id) = moved_id {
            self.ascending = false;
            directory
                .get_mut(moved_id)
                .expect("remaining payload directory")
                .position = position;
        } else if self.entries.is_empty() {
            self.ascending = true;
        }
        value
    }

    fn remove_payload_discard(
        &mut self,
        directory: &mut GameEntityDirectory<K>,
        id: EntityId<K>,
        position: usize,
    ) where
        T: Clone,
    {
        self.changed(id);
        self.order.take();
        let moved_id = (position + 1 != self.entries.len())
            .then(|| self.entries.last().expect("occupied store").0);
        self.entries.swap_remove_discard(position);
        if let Some(moved_id) = moved_id {
            self.ascending = false;
            directory
                .get_mut(moved_id)
                .expect("remaining payload directory")
                .position = position;
        } else if self.entries.is_empty() {
            self.ascending = true;
        }
    }
}
