//! Refresh printed source identities from the owning store's bounded write log.
use super::{
    Arc, CharacteristicError, CharacteristicRules, DefinitionCatalog, GameInstanceId, MagicState,
    ObjectId, StaticContributionSourceIndex, base_static_contribution_scopes, targets,
};

impl MagicState {
    pub fn with_static_source_index<T>(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        read: impl FnOnce(&StaticContributionSourceIndex) -> T,
    ) -> Result<T, CharacteristicError> {
        let runtime = self
            .instances
            .runtime(game)
            .ok_or(CharacteristicError::UnknownObject)?;
        let store = &runtime.objects;
        let mut cache = runtime.indexes.static_sources.index.borrow_mut();
        if cache
            .as_ref()
            .is_none_or(|index| index.mutation != store.mutation())
        {
            self.refresh_static_source_index(
                game,
                catalog,
                rules,
                store,
                &mut cache,
                &runtime.indexes.static_sources.stable_cache,
            )?;
        }
        let index = cache.as_deref().expect("initialized static source index");
        // A derivation in such a game reads more than its own object, even
        // while no source applies: the next card to reach a graveyard can be
        // one.
        if !index.zone_supplier_cards.is_empty() {
            super::super::note_board_read();
        }
        Ok(read(index))
    }

    #[cold]
    #[inline(never)]
    fn refresh_static_source_index(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        store: &crate::state::game_entity_store::GameEntityStore<
            vizier_core::ObjectKey,
            crate::state::ObjectState,
        >,
        cache: &mut Option<Arc<StaticContributionSourceIndex>>,
        stable_cache: &std::cell::Cell<Option<(u64, bool)>>,
    ) -> Result<(), CharacteristicError> {
        // Take the old entry so an error cannot leave a partially refreshed
        // index installed. A later query then retries the full builder.
        let updated = if let Some(mut index) = cache.take()
            && let Some(changes) = store.changes_since(index.mutation)
        {
            let index_mut = Arc::make_mut(&mut index);
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            let mut visited = 0;
            for object in changes {
                index_mut.remove(object);
                if store.get(&self.object_directory, object).is_some() {
                    index_mut.refresh_object(self, catalog, rules, object)?;
                }
                #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
                {
                    visited += 1;
                }
            }
            index_mut.mutation = store.mutation();
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            super::super::profile::record_static_contribution_source_refresh(visited);
            index
        } else {
            Arc::new(StaticContributionSourceIndex::build_base_candidates(
                self, game, catalog, rules,
            )?)
        };
        let stable = updated.observer_sources.is_empty()
            && updated.sources.all.is_empty()
            && updated.keyword_grant_sources.all.is_empty();
        stable_cache.set(Some((updated.mutation, stable)));
        *cache = Some(updated);
        // A read of an unchanged store returns what this already proved.
        if super::super::verifying_memos() {
            assert_eq!(
                cache.as_deref().expect("initialized static source index"),
                &StaticContributionSourceIndex::build_base_candidates(self, game, catalog, rules)?,
                "incremental static sources must match the complete scan",
            );
        }
        Ok(())
    }
}

impl StaticContributionSourceIndex {
    fn remove(&mut self, object: ObjectId) {
        self.sources.remove(object);
        self.before_power_toughness.remove(object);
        self.control.remove(object);
        self.base_power_toughness.remove(object);
        self.land_mana_production.remove(object);
        self.keyword_grant_sources.remove(object);
        targets::remove_id(&mut self.observer_sources, object);
        targets::remove_id(&mut self.zone_supplier_cards, object);
        targets::remove_id(&mut self.static_granters, object);
        targets::remove_id(&mut self.ability_removal_sources, object);
        targets::remove_id(&mut self.keyword_removal_sources, object);
        targets::remove_id(&mut self.zone_reaching, object);
    }

    fn refresh_object(
        &mut self,
        state: &MagicState,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        object: ObjectId,
    ) -> Result<(), CharacteristicError> {
        let (all, before, land_mana, base, removal, self_only, control, grants_static, reaches) =
            base_static_contribution_scopes(state, catalog, rules, object)?;
        for (present, candidates) in [
            (all, &mut self.sources),
            (before, &mut self.before_power_toughness),
            (control, &mut self.control),
            (base, &mut self.base_power_toughness),
            (land_mana, &mut self.land_mana_production),
        ] {
            if present {
                candidates.insert(object, self_only);
            }
        }
        if super::observers::candidate(state, catalog, rules, object) {
            targets::insert_id(&mut self.observer_sources, object);
        }
        if targets::supplies_from_a_zone(state, catalog, object) {
            targets::insert_id(&mut self.zone_supplier_cards, object);
        }
        if removal {
            targets::insert_id(&mut self.ability_removal_sources, object);
        }
        if grants_static {
            targets::insert_id(&mut self.static_granters, object);
        }
        if reaches {
            targets::insert_id(&mut self.zone_reaching, object);
        }
        let (removes, grants, self_grants) =
            targets::printed_keyword_changes(state, catalog, object);
        if removes {
            targets::insert_id(&mut self.keyword_removal_sources, object);
        }
        if grants {
            self.keyword_grant_sources.insert(object, self_grants);
        }
        Ok(())
    }
}
