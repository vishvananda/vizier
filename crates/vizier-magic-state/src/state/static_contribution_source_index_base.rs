//! Skip the layer-7b static query when no base-setting source is present.
use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, GameInstanceId, MagicState,
    ObjectId, StaticContributionSourceScope,
};
impl MagicState {
    /// A conservative absence proof covering every indexed characteristic
    /// source family, including separate keyword and ability-removal sources.
    /// The caller must also exclude retained effects, which may grant sources.
    pub fn has_no_static_characteristic_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        self.with_static_source_index(game, catalog, rules, |index| {
            index.sources.all.is_empty()
                && index.before_power_toughness.all.is_empty()
                && index.base_power_toughness.all.is_empty()
                && index.land_mana_production.all.is_empty()
                && index.ability_removal_sources.is_empty()
                && index.keyword_removal_sources.is_empty()
                && index.keyword_grant_sources.all.is_empty()
        })
    }

    /// The same proof for a spell or a card outside the battlefield, which a
    /// contribution reaches only from the sources that the index names.
    pub fn has_no_static_zone_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        self.with_static_source_index(game, catalog, rules, |index| {
            index.zone_reaching.is_empty()
                && index.static_granters.is_empty()
                && index.keyword_removal_sources.is_empty()
                && index.keyword_grant_sources.all.is_empty()
        })
    }

    /// The caller must exclude retained effects, including ability grants.
    pub fn has_printed_control_source(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        self.with_static_source_index(game, catalog, rules, |index| !index.control.all.is_empty())
    }

    pub fn has_static_base_power_toughness_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        self.has_static_contribution_sources(
            game,
            catalog,
            rules,
            StaticContributionSourceScope::BasePowerToughness,
        )
    }

    pub fn has_static_contribution_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        scope: StaticContributionSourceScope,
    ) -> Result<bool, CharacteristicError> {
        // A captured grant can introduce a static source absent from the printed
        // source index. The candidate query already widens for these grants;
        // its early-exit predicate must use the same conservative contract.
        if self.characteristic_effects_may_grant_abilities(game, rules)?
            || self.has_retained_static(game)?
        {
            return Ok(true);
        }
        // A granted static ability supplies its contributions too.
        self.with_static_source_index(game, catalog, rules, |index| {
            !index.sources(scope).is_empty() || !index.static_granters.is_empty()
        })
    }

    /// Whether an object of `game` grants a static ability that has a
    /// contribution.
    pub fn has_static_ability_granters(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        self.with_static_source_index(game, catalog, rules, |index| {
            !index.static_granters.is_empty()
        })
    }
    pub fn static_ability_removal_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<Vec<ObjectId>, CharacteristicError> {
        let sources = self.with_static_source_index(
            game,
            catalog,
            rules,
            |index| -> Result<_, CharacteristicError> {
                if index.ability_removal_sources.is_empty() {
                    return Ok(None);
                }
                // A granted ability can change which printed sources qualify.
                let sources = if super::super::verifying_memos()
                    || self.characteristic_effects_may_grant_abilities(game, rules)?
                    || self.has_retained_static(game)?
                {
                    &index.before_power_toughness.all
                } else {
                    &index.ability_removal_sources
                };
                Ok(Some(sources.clone()))
            },
        )??;
        // An empty index proves absence without a candidate query.
        let Some(sources) = sources else {
            return Ok(Vec::new());
        };
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::super::profile::record_static_contribution_source_query(sources.len());
        if !sources.is_empty() {
            super::super::note_read(super::super::MemoReads::STRUCTURE);
        }
        Ok(sources)
    }
}
