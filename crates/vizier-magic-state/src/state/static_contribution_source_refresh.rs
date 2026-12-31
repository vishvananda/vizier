//! Refresh printed source identities from the owning store's bounded write log.
use super::{
    Arc, BattlefieldFlags, CharacteristicError, CharacteristicRules, DefinitionCatalog,
    GameInstanceId, MagicState, ObjectId, StaticContributionSourceIndex,
    base_static_contribution_scopes, targets,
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
            .is_none_or(|index| index.mutation != store.static_mutation())
        {
            self.refresh_static_source_index(
                game,
                catalog,
                rules,
                store,
                &mut cache,
                &runtime.indexes.static_sources.flags_cache,
            )?;
        }
        let index = cache.as_deref().expect("initialized static source index");
        // A derivation in such a game reads more than its own object, even
        // while no source applies: the next card to reach a graveyard can be
        // one.
        if !index.zone_supplier_cards.is_empty() {
            super::super::note_read(super::super::MemoReads::STRUCTURE);
        }
        Ok(read(index))
    }

    #[cold]
    #[inline(never)]
    fn build_full_static_source_index(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<Arc<StaticContributionSourceIndex>, CharacteristicError> {
        Ok(Arc::new(
            StaticContributionSourceIndex::build_base_candidates(self, game, catalog, rules)?,
        ))
    }

    #[cold]
    #[inline(never)]
    fn verify_static_source_index(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        index: &StaticContributionSourceIndex,
    ) -> Result<(), CharacteristicError> {
        assert_eq!(
            index,
            &StaticContributionSourceIndex::build_base_candidates(self, game, catalog, rules)?,
            "incremental static sources must match the complete scan",
        );
        Ok(())
    }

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
        flags_cache: &std::cell::Cell<Option<BattlefieldFlags>>,
    ) -> Result<(), CharacteristicError> {
        // Take the old entry so an error cannot leave a partially refreshed
        // index installed. A later query then retries the full builder.
        let updated = if let Some(mut index) = cache.take()
            && let Some(changes) = store.static_changes_since(index.mutation)
        {
            let index_mut = Arc::make_mut(&mut index);
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            let mut visited = 0;
            for object in changes {
                if !index_mut.is_empty() {
                    index_mut.remove_non_empty(object);
                }
                if store.get(&self.object_directory, object).is_some() {
                    index_mut.refresh_object(self, game, catalog, rules, object)?;
                }
                #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
                {
                    visited += 1;
                }
            }
            index_mut.mutation = store.static_mutation();
            index_mut.recompute_summaries(self, catalog, rules);
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            super::super::profile::record_static_contribution_source_refresh(visited);
            index
        } else {
            self.build_full_static_source_index(game, catalog, rules)?
        };
        let has_variant_deck = self
            .instances
            .runtime(game)
            .is_some_and(|runtime| {
                runtime
                    .state
                    .regions
                    .values()
                    .iter()
                    .any(crate::state::variant_deck::is_variant_deck)
            });
        flags_cache.set(Some(BattlefieldFlags {
            mutation: updated.mutation,
            has_variant_deck,
            stable: updated.is_stable(),
            observer_free: updated.is_observer_free(),
            static_free: updated.is_static_free(),
            sba_safe: updated.is_sba_safe(),
            vanilla_combat: updated.is_vanilla_combat(),
            no_activated_permanents: updated.is_no_activated_permanents(),
            layer7_anthems_empty: updated.is_layer7_anthems_empty(),
            no_non_battlefield_triggers: updated.is_no_non_battlefield_triggers(),
            simple_zone_change_triggers_only: updated.simple_zone_change_triggers_only,
            trigger_mask: updated.trigger_mask,
        }));
        *cache = Some(updated);
        // A read of an unchanged store returns what this already proved.
        if super::super::verifying_memos() {
            self.verify_static_source_index(
                game,
                catalog,
                rules,
                cache.as_deref().expect("initialized static source index"),
            )?;
        }
        Ok(())
    }
}

impl StaticContributionSourceIndex {
    #[inline]
    fn is_empty(&self) -> bool {
        self.sources.all.is_empty()
            && self.before_power_toughness.all.is_empty()
            && self.control.all.is_empty()
            && self.base_power_toughness.all.is_empty()
            && self.land_mana_production.all.is_empty()
            && self.ability_removal_sources.is_empty()
            && self.keyword_removal_sources.is_empty()
            && self.keyword_grant_sources.all.is_empty()
            && self.observer_sources.is_empty()
            && self.non_pt_observer_sources.is_empty()
            && self.static_rule_sources.is_empty()
            && self.sba_unsafe_sources.is_empty()
            && self.keyworded_permanents.is_empty()
            && self.activated_permanents.is_empty()
            && self.non_battlefield_trigger_objects.is_empty()
            && self.zone_supplier_cards.is_empty()
            && self.static_granters.is_empty()
            && self.zone_reaching.is_empty()
    }

    #[cold]
    #[inline(never)]
    fn remove_non_empty(&mut self, object: ObjectId) {
        self.sources.remove(object);
        self.before_power_toughness.remove(object);
        self.control.remove(object);
        self.base_power_toughness.remove(object);
        self.land_mana_production.remove(object);
        self.keyword_grant_sources.remove(object);
        targets::remove_id(&mut self.observer_sources, object);
        targets::remove_id(&mut self.non_pt_observer_sources, object);
        targets::remove_id(&mut self.static_rule_sources, object);
        targets::remove_id(&mut self.sba_unsafe_sources, object);
        targets::remove_id(&mut self.keyworded_permanents, object);
        targets::remove_id(&mut self.activated_permanents, object);
        targets::remove_id(&mut self.non_battlefield_trigger_objects, object);
        targets::remove_id(&mut self.zone_supplier_cards, object);
        targets::remove_id(&mut self.static_granters, object);
        targets::remove_id(&mut self.ability_removal_sources, object);
        targets::remove_id(&mut self.keyword_removal_sources, object);
        targets::remove_id(&mut self.zone_reaching, object);
    }

    fn refresh_object(
        &mut self,
        state: &MagicState,
        game: GameInstanceId,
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
        if super::observers::non_pt_observer_candidate(state, catalog, rules, object) {
            targets::insert_id(&mut self.non_pt_observer_sources, object);
        }
        if super::observers::static_rule_candidate(state, catalog, rules, object) {
            targets::insert_id(&mut self.static_rule_sources, object);
        }
        if super::observers::sba_unsafe_candidate(state, catalog, rules, object) {
            targets::insert_id(&mut self.sba_unsafe_sources, object);
        }
        if super::anthems::permanent_has_combat_keywords(state, catalog, object) {
            targets::insert_id(&mut self.keyworded_permanents, object);
        }
        if super::anthems::permanent_has_activated_ability(state, catalog, object) {
            targets::insert_id(&mut self.activated_permanents, object);
        }
        if super::anthems::object_has_non_battlefield_trigger(state, game, catalog, object) {
            targets::insert_id(&mut self.non_battlefield_trigger_objects, object);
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
