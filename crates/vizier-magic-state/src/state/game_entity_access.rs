//! Shared typed adapters for game-owned entity families.
//! Payload layout and allocator behavior live in `game_entity_store`; these views
//! bridge existing trusted callers and flat snapshot/hash traversal during migration.

macro_rules! game_entity_read_access {
    ($read:ident, $key:ty, $id:ty, $value:ty, $access:ident, $invalid:ident) => {
        #[doc(hidden)]
        pub struct $read<'a> {
            instances: &'a GameInstances,
            directory: &'a Directory,
        }

        impl<'a> $read<'a> {
            #[must_use]
            #[inline]
            pub fn contains(&self, id: $id) -> bool {
                self.get(id).is_some()
            }

            #[must_use]
            #[inline]
            pub fn get(&self, id: $id) -> Option<&'a $value> {
                let location = *self.directory.get(id)?;
                self.instances
                    .runtime(location.game)?
                    .$access
                    .get_at(id, location)
            }

            #[cfg_attr(feature = "scan-profiling", track_caller)]
            #[inline]
            pub fn iter(&self) -> impl Iterator<Item = ($id, &'a $value)> + use<'a> {
                let instances = self.instances;
                self.directory.iter().filter_map(move |(id, location)| {
                    Some((
                        id,
                        instances
                            .runtime(location.game)?
                            .$access
                            .get_at(id, *location)?,
                    ))
                })
            }

            #[cfg_attr(feature = "scan-profiling", track_caller)]
            #[inline]
            pub fn in_game(
                &self,
                game: GameInstanceId,
            ) -> impl Iterator<Item = ($id, &'a $value)> + use<'a> {
                let rows = self
                    .instances
                    .runtime(game)
                    .into_iter()
                    .flat_map(|runtime| runtime.$access.iter_rows());
                #[cfg(feature = "scan-profiling")]
                let rows = super::scan_profile::track(
                    rows,
                    std::any::type_name::<$key>(),
                    super::scan_profile::Scope::Game(game.index()),
                    super::scan_profile::Rows::Entity,
                );
                rows
            }

            #[must_use]
            #[inline]
            pub fn allocation(&self) -> &'a Directory {
                self.directory
            }

            #[must_use]
            #[inline]
            pub fn len(&self) -> usize {
                self.directory.len()
            }

            #[must_use]
            #[inline]
            pub fn is_empty(&self) -> bool {
                self.directory.is_empty()
            }

            /// # Errors
            /// Returns an allocator error if the requested identities exceed capacity.
            #[inline]
            pub fn next_ids(&self, count: usize) -> Result<Vec<$id>, ArenaError> {
                self.directory.next_ids(count)
            }

            /// # Errors
            /// Returns an allocator error if the request exceeds the live-entry limit.
            #[inline]
            pub fn next_ids_with_limit(
                &self,
                count: usize,
                maximum_live: usize,
            ) -> Result<Vec<$id>, ArenaError> {
                self.directory.next_ids_with_limit(count, maximum_live)
            }

            #[must_use]
            #[inline]
            pub fn slot_count(&self) -> usize {
                self.directory.slot_count()
            }

            #[must_use]
            pub fn slot_at(&self, slot: usize) -> Option<ArenaSlotRef<'a, $value>> {
                match self.directory.slot_at(slot)? {
                    ArenaSlotRef::Vacant { generation } => {
                        Some(ArenaSlotRef::Vacant { generation })
                    }
                    ArenaSlotRef::Occupied {
                        generation,
                        value: location,
                    } => {
                        let id =
                            <$id>::from_parts(u32::try_from(slot).expect("arena slot"), generation);
                        let value = self
                            .instances
                            .runtime(location.game)
                            .and_then(|runtime| runtime.$access.get_at(id, *location))
                            .expect("validated entity directory");
                        Some(ArenaSlotRef::Occupied { generation, value })
                    }
                }
            }

            /// Exposes the legacy slot order to trusted hashing and snapshot adapters.
            ///
            /// # Panics
            /// Panics if an unchecked directory has no corresponding live payload.
            #[must_use]
            #[cfg_attr(feature = "scan-profiling", track_caller)]
            pub fn slots(
                &self,
            ) -> impl ExactSizeIterator<Item = ArenaSlotRef<'a, $value>> + use<'a> {
                let instances = self.instances;
                self.directory
                    .slots()
                    .enumerate()
                    .map(move |(slot, entry)| match entry {
                        ArenaSlotRef::Vacant { generation } => ArenaSlotRef::Vacant { generation },
                        ArenaSlotRef::Occupied {
                            generation,
                            value: location,
                        } => {
                            let id = <$id>::from_parts(
                                u32::try_from(slot).expect("arena slot"),
                                generation,
                            );
                            let value = instances
                                .runtime(location.game)
                                .and_then(|runtime| runtime.$access.get_at(id, *location))
                                .expect("validated entity directory");
                            ArenaSlotRef::Occupied { generation, value }
                        }
                    })
            }

            #[must_use]
            pub fn snapshot(&self) -> GenerationalArenaSnapshot<$value> {
                GenerationalArenaSnapshot {
                    slots: self
                        .slots()
                        .map(|slot| match slot {
                            ArenaSlotRef::Vacant { generation } => {
                                ArenaSlotSnapshot::Vacant { generation }
                            }
                            ArenaSlotRef::Occupied { generation, value } => {
                                ArenaSlotSnapshot::Occupied {
                                    generation,
                                    value: value.clone(),
                                }
                            }
                        })
                        .collect(),
                    free: self.directory.free_stack().to_vec(),
                }
            }

            pub(super) fn validate(&self) -> Result<(), super::StateValidationError> {
                for (id, location) in self.directory.iter() {
                    if self
                        .get(id)
                        .is_none_or(|value| value.id != id || value.game != location.game)
                    {
                        return Err(super::StateValidationError::$invalid);
                    }
                }
                for (game, _) in self.instances.iter() {
                    for (id, value) in self.in_game(game) {
                        if value.game != game
                            || self
                                .directory
                                .get(id)
                                .is_none_or(|location| location.game != game)
                        {
                            return Err(super::StateValidationError::$invalid);
                        }
                    }
                }
                Ok(())
            }
        }
    };
}

macro_rules! game_entity_write_access {
    ($write:ident, $id:ty, $value:ty, $access:ident $(, $removal_undo:ident)?) => {
        #[doc(hidden)]
        pub struct $write<'a> {
            instances: &'a mut GameInstances,
            directory: &'a mut Directory,
        }

        impl<'a> $write<'a> {
            /// Visits payloads in canonical ID order without collecting mutable references.
            #[cfg_attr(feature = "scan-profiling", track_caller)]
            #[inline]
            pub fn for_each_mut(&mut self, mut visit: impl FnMut($id, &mut $value)) {
                for (id, location) in self.directory.iter() {
                    if let Some(value) = self
                        .instances
                        .runtime_mut(location.game)
                        .and_then(|runtime| runtime.$access.get_at_mut(id, *location))
                    {
                        visit(id, value);
                    }
                }
            }

            #[must_use]
            #[inline]
            pub fn get_mut(self, id: $id) -> Option<&'a mut $value> {
                let location = *self.directory.get(id)?;
                self.instances
                    .runtime_mut(location.game)?
                    .$access
                    .get_at_mut(id, location)
            }

            #[must_use]
            #[inline]
            pub fn get_mut_markers_only(self, id: $id) -> Option<&'a mut $value> {
                let location = *self.directory.get(id)?;
                self.instances
                    .runtime_mut(location.game)?
                    .$access
                    .get_at_mut_markers_only(id, location)
            }

            #[must_use]
            #[inline]
            pub fn get_mut_unchanged(self, id: $id) -> Option<&'a mut $value> {
                let location = *self.directory.get(id)?;
                self.instances
                    .runtime_mut(location.game)?
                    .$access
                    .get_at_mut_unchanged(id, location)
            }

            /// # Errors
            /// Returns an error for a retired/unknown game or exhausted allocator.
            #[inline]
            pub fn insert(&mut self, value: $value) -> Result<$id, ArenaError> {
                let runtime = self
                    .instances
                    .runtime_mut(value.game)
                    .ok_or(ArenaError::InvalidSnapshot("entity game is not live"))?;
                runtime.$access.insert_with(self.directory, |_| value)
            }

            /// # Errors
            /// Returns an error for a retired/unknown game or exhausted allocator.
            #[inline]
            pub fn insert_with(
                &mut self,
                make_value: impl FnOnce($id) -> $value,
            ) -> Result<$id, ArenaError> {
                let id = self.directory.next_ids(1)?[0];
                self.insert(make_value(id))
            }

            /// # Errors
            /// Returns an error for a missing, foreign or generation-exhausted entity.
            #[inline]
            pub fn remove(&mut self, id: $id) -> Result<$value, ArenaError> {
                let game = self.directory.get(id).ok_or(ArenaError::StaleId)?.game;
                let runtime = self
                    .instances
                    .runtime_mut(game)
                    .ok_or(ArenaError::StaleId)?;
                runtime.$access.remove(self.directory, id)
            }

            /// Removes an entity without cloning its payload when its chunk is
            /// shared.
            ///
            /// # Errors
            /// Returns an error for a missing, foreign or generation-exhausted entity.
            #[inline]
            pub fn remove_discard(&mut self, id: $id) -> Result<(), ArenaError> {
                let game = self.directory.get(id).ok_or(ArenaError::StaleId)?.game;
                let runtime = self
                    .instances
                    .runtime_mut(game)
                    .ok_or(ArenaError::StaleId)?;
                runtime.$access.remove_discard(self.directory, id)
            }

            pub(super) fn rollback_insert(&mut self, id: $id) -> Result<$value, ArenaError> {
                let game = self.directory.get(id).ok_or(ArenaError::StaleId)?.game;
                let runtime = self
                    .instances
                    .runtime_mut(game)
                    .ok_or(ArenaError::StaleId)?;
                runtime.$access.rollback_insert(self.directory, id)
            }

            $(pub(super) fn $removal_undo(
                &mut self,
                id: $id,
                value: $value,
            ) -> Result<(), ArenaError> {
                let runtime = self
                    .instances
                    .runtime_mut(value.game)
                    .ok_or(ArenaError::StaleId)?;
                runtime.$access.rollback_remove(self.directory, id, value)
            })?
        }
    };
}

macro_rules! game_entity_access {
    ($read:ident, $write:ident, $key:ty, $id:ty, $value:ty,
     $access:ident, $access_mut:ident, $directory:ident, $load:ident, $invalid:ident
     $(, $removal_undo:ident)?) => {
        use vizier_core::{
            ArenaError, ArenaSlotRef, ArenaSlotSnapshot, GenerationalArena,
            GenerationalArenaSnapshot,
        };

        use super::game_entity_store::GameEntityLocation;
        use super::{
            GameEntityDirectory, GameInstanceId, GameInstances, MagicState, MagicStateRecord,
        };

        type Directory = GameEntityDirectory<$key>;

        game_entity_read_access!($read, $key, $id, $value, $access, $invalid);
        game_entity_write_access!($write, $id, $value, $access $(, $removal_undo)?);

        impl MagicState {
            #[doc(hidden)]
            #[must_use]
            pub fn $access(&self) -> $read<'_> {
                $read {
                    instances: &self.instances,
                    directory: &self.$directory,
                }
            }
            #[doc(hidden)]
            pub fn $access_mut(&mut self) -> $write<'_> {
                // Whatever is derived from this state is about to be stale.
                self.memo_epoch.renew();
                $write {
                    instances: &mut self.instances,
                    directory: &mut self.$directory,
                }
            }
        }
        impl MagicStateRecord {
            #[doc(hidden)]
            #[must_use]
            pub fn $access(&self) -> $read<'_> {
                $read {
                    instances: &self.instances,
                    directory: &self.$directory,
                }
            }
            #[doc(hidden)]
            pub fn $access_mut(&mut self) -> $write<'_> {
                $write {
                    instances: &mut self.instances,
                    directory: &mut self.$directory,
                }
            }
        }
        impl GameInstances {
            /// Loads the existing flat snapshot layout into game-owned payload stores.
            ///
            /// # Errors
            /// Rejects invalid allocator metadata, nonempty stores or non-live owners.
            #[doc(hidden)]
            pub fn $load(
                &mut self,
                snapshot: GenerationalArenaSnapshot<$value>,
            ) -> Result<Directory, ArenaError> {
                let arena = GenerationalArena::<$key, _>::from_snapshot(snapshot)?;
                if self
                    .iter()
                    .any(|(game, _)| !self.runtime(game).expect("live game").$access.is_empty())
                    || arena
                        .iter()
                        .any(|(_, value)| self.runtime(value.game).is_none())
                {
                    return Err(ArenaError::InvalidSnapshot(
                        "entity game is not empty and live",
                    ));
                }
                let slots = arena
                    .slots()
                    .enumerate()
                    .map(|(slot, entry)| match entry {
                        ArenaSlotRef::Vacant { generation } => {
                            ArenaSlotSnapshot::Vacant { generation }
                        }
                        ArenaSlotRef::Occupied { generation, value } => {
                            let id = <$id>::from_parts(
                                u32::try_from(slot).expect("arena slot"),
                                generation,
                            );
                            let position = self
                                .runtime_mut(value.game)
                                .expect("checked live owner")
                                .$access
                                .load(id, value.clone())
                                .expect("unique arena slot");
                            ArenaSlotSnapshot::Occupied {
                                generation,
                                value: GameEntityLocation {
                                    game: value.game,
                                    position,
                                },
                            }
                        }
                    })
                    .collect();
                Directory::from_snapshot(GenerationalArenaSnapshot {
                    slots,
                    free: arena.free_stack().to_vec(),
                })
            }
        }
    };
}
