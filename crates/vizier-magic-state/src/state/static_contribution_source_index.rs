use std::cell::RefCell;
use std::sync::Arc;

use vizier_content_magic::{DefinitionCatalog, StaticOperation};
use vizier_core::ObjectId;

#[path = "static_contribution_source_anthems.rs"]
mod anthems;
pub use anthems::{
    Layer7Anthem, Layer7AnthemSlice, Layer7PtEffect, battlefield_trigger_bits,
    is_nonnegative_pure_layer7_pt_effect, summarize_pure_layer7_pt_effects,
};
#[path = "static_contribution_source_index_base.rs"]
mod base;
#[path = "static_contribution_source_observers.rs"]
mod observers;
#[path = "static_contribution_source_cache.rs"]
mod printed;
#[cfg(feature = "test-support")]
pub use printed::PrintedSourceCache;
#[path = "static_contribution_source_refresh.rs"]
mod refresh;
#[path = "static_contribution_source_targets.rs"]
mod targets;
use targets::SourceCandidates;

/// Whether an object's abilities make it a source of each query, supply only
/// itself, grant a static ability that has a contribution, and reach an
/// object that is not a permanent.
type Scopes = (bool, bool, bool, bool, bool, bool, bool, bool, bool);

use super::{CharacteristicError, CharacteristicRules, GameInstanceId, MagicState, ObjectRole};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticContributionSourceScope {
    All,
    BeforePowerToughness,
    Control,
    BasePowerToughness,
    LandManaProduction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The cached queries are independent and can hold at the same time"
)]
pub(super) struct BattlefieldFlags {
    pub(super) mutation: u64,
    pub(super) command_zone_states_rules: bool,
    pub(super) stable: bool,
    pub(super) observer_free: bool,
    pub(super) static_free: bool,
    pub(super) sba_safe: bool,
    pub(super) vanilla_combat: bool,
    pub(super) no_activated_permanents: bool,
    pub(super) layer7_anthems_empty: bool,
    pub(super) no_non_battlefield_triggers: bool,
    pub(super) simple_zone_change_triggers_only: bool,
    pub(super) trigger_mask: u32,
}

/// The index behind a shared pointer, as the characteristic index is: a
/// clone shares it until either invalidates its own.
#[derive(Debug, Default)]
pub struct StaticContributionSourceIndexCache {
    index: RefCell<Option<Arc<StaticContributionSourceIndex>>>,
    /// Fast-path `(object_store_mutation, stable, observer_free)` cache checked
    /// without borrowing the `RefCell`.
    flags_cache: std::cell::Cell<Option<BattlefieldFlags>>,
}

#[cfg(feature = "test-support")]
impl StaticContributionSourceIndexCache {
    #[inline]
    pub fn is_populated(&self) -> bool {
        self.index.borrow().is_some()
    }
}

impl Clone for StaticContributionSourceIndexCache {
    fn clone(&self) -> Self {
        Self {
            index: RefCell::new(self.index.borrow().clone()),
            flags_cache: std::cell::Cell::new(self.flags_cache.get()),
        }
    }
}

impl PartialEq for StaticContributionSourceIndexCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for StaticContributionSourceIndexCache {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StaticContributionSourceIndex {
    mutation: u64,
    #[doc(hidden)]
    pub sources: SourceCandidates,
    before_power_toughness: SourceCandidates,
    control: SourceCandidates,
    base_power_toughness: SourceCandidates,
    land_mana_production: SourceCandidates,
    #[doc(hidden)]
    pub ability_removal_sources: Vec<ObjectId>,
    keyword_removal_sources: Vec<ObjectId>,
    keyword_grant_sources: SourceCandidates,
    observer_sources: Vec<ObjectId>,
    non_pt_observer_sources: Vec<ObjectId>,
    static_rule_sources: Vec<ObjectId>,
    sba_unsafe_sources: Vec<ObjectId>,
    keyworded_permanents: Vec<ObjectId>,
    activated_permanents: Vec<ObjectId>,
    non_battlefield_trigger_objects: Vec<ObjectId>,
    layer7_anthems: Option<Layer7AnthemSlice>,
    simple_zone_change_triggers_only: bool,
    trigger_mask: u32,
    /// Cards that can affect other objects from outside the battlefield. One
    /// of them can reach such a zone with no change to the battlefield.
    zone_supplier_cards: Vec<ObjectId>,
    /// The objects that grant a static ability with a contribution. Its
    /// recipient is a source that no printed scan finds.
    static_granters: Vec<ObjectId>,
    /// The sources with a contribution that can describe a spell or a card
    /// outside the battlefield. Only they are read for such an object.
    zone_reaching: Vec<ObjectId>,
}

impl MagicState {
    #[inline]
    pub fn static_contribution_source_candidates(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        scope: StaticContributionSourceScope,
    ) -> Result<Vec<ObjectId>, CharacteristicError> {
        let sources = self.with_static_source_index(game, catalog, rules, |index| {
            index.sources(scope).to_vec()
        })?;
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_static_contribution_source_query(sources.len());
        if !sources.is_empty() {
            // A static ability may apply: the derivation reads its sources.
            super::note_read(super::MemoReads::STRUCTURE);
        }
        Ok(sources)
    }

    /// Whether an object of the game can have a static ability that another
    /// object or an effect gave it.
    #[inline]
    pub fn static_abilities_may_be_granted(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        let granters = self.with_static_source_index(game, catalog, rules, |index| {
            !index.static_granters.is_empty()
        })?;
        Ok(granters || self.characteristic_effects_may_grant_abilities(game, rules)?)
    }

    /// Whether `object` is a static contribution source as the index of its
    /// game has it, or `None` when that index is absent or out of date.
    #[inline]
    pub fn known_static_source(&self, object: ObjectId) -> Option<bool> {
        let game = self.objects().get(object)?.game;
        let runtime = self.instances.runtime(game)?;
        let index = runtime.indexes.static_sources.index.borrow();
        let index = index.as_ref()?;
        if index.mutation != runtime.objects.static_mutation() {
            return None;
        }
        Some(
            index.sources.all.binary_search(&object).is_ok()
                || index
                    .before_power_toughness
                    .all
                    .binary_search(&object)
                    .is_ok()
                || index.keyword_removal_sources.binary_search(&object).is_ok(),
        )
    }

    pub fn validate_static_contribution_source_index(
        &self,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        for (game, _) in self.instances.iter() {
            let active =
                StaticContributionSourceIndex::build_active_reference(self, game, catalog, rules)?;
            let may_grant = self.characteristic_effects_may_grant_abilities(game, rules)?;
            let may_grant_removal = may_grant || self.has_retained_static(game)?;
            let valid = self.with_static_source_index(game, catalog, rules, |index| {
                let covers_removal = if may_grant_removal {
                    active.ability_removal_sources.is_empty()
                        || !index.ability_removal_sources.is_empty()
                } else {
                    active
                        .ability_removal_sources
                        .iter()
                        .all(|id| index.ability_removal_sources.binary_search(id).is_ok())
                };
                index
                    .keyword_grant_sources
                    .covers(&active.keyword_grant_sources)
                    && covers_removal
                    && (may_grant
                        || active
                            .static_granters
                            .iter()
                            .all(|id| index.static_granters.binary_search(id).is_ok()))
                    && active
                        .keyword_removal_sources
                        .iter()
                        .all(|id| index.keyword_removal_sources.binary_search(id).is_ok())
                    && (may_grant
                        || active
                            .zone_reaching
                            .iter()
                            .all(|id| index.zone_reaching.binary_search(id).is_ok()))
                    && (may_grant
                        || [
                            StaticContributionSourceScope::All,
                            StaticContributionSourceScope::BeforePowerToughness,
                            StaticContributionSourceScope::Control,
                            StaticContributionSourceScope::BasePowerToughness,
                            StaticContributionSourceScope::LandManaProduction,
                        ]
                        .into_iter()
                        .all(|scope| index.candidates(scope).covers(active.candidates(scope))))
            })?;
            if !valid || !self.validate_observer_sources(game, catalog, rules)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    #[cfg(any(test, feature = "performance-harness", feature = "test-support"))]
    #[inline]
    pub fn invalidate_static_contribution_source_index(&mut self) {
        for game in self
            .instances
            .iter()
            .map(|(game, _)| game)
            .collect::<Vec<_>>()
        {
            self.invalidate_static_contribution_source_index_in(game);
        }
    }

    #[inline]
    pub fn invalidate_static_contribution_source_index_in(&mut self, game: GameInstanceId) {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_static_contribution_source_index_invalidation();
        if let Some(runtime) = self.instances.runtime_mut(game) {
            runtime.indexes.static_sources.index.get_mut().take();
            runtime.indexes.static_sources.flags_cache.set(None);
        }
    }

    #[cfg(all(any(test, feature = "test-support"), feature = "performance-harness"))]
    pub fn omit_static_contribution_sources_for_test(
        &mut self,
        scope: StaticContributionSourceScope,
    ) {
        let game = self.active_game_id();
        let runtime = self.instances.runtime_mut(game).expect("active game");
        runtime.indexes.static_sources.flags_cache.set(None);
        let index = Arc::make_mut(
            runtime
                .indexes
                .static_sources
                .index
                .get_mut()
                .as_mut()
                .expect("test must build the static contribution source index first"),
        );
        match scope {
            StaticContributionSourceScope::All => index.sources.clear(),
            StaticContributionSourceScope::BasePowerToughness => index.base_power_toughness.clear(),
            StaticContributionSourceScope::Control => index.control.clear(),
            StaticContributionSourceScope::BeforePowerToughness => {
                index.before_power_toughness.clear();
            }
            StaticContributionSourceScope::LandManaProduction => {
                index.land_mana_production.clear();
            }
        }
    }
}

impl StaticContributionSourceIndex {
    pub(super) fn is_stable(&self) -> bool {
        self.observer_sources.is_empty()
            && self.sources.all.is_empty()
            && self.keyword_grant_sources.all.is_empty()
    }

    pub(super) fn is_static_free(&self) -> bool {
        self.static_rule_sources.is_empty()
            && self.before_power_toughness.all.is_empty()
            && self.control.all.is_empty()
            && self.land_mana_production.all.is_empty()
            && self.keyword_grant_sources.all.is_empty()
            && self.keyword_removal_sources.is_empty()
            && self.ability_removal_sources.is_empty()
            && self.static_granters.is_empty()
            && self.zone_reaching.is_empty()
            && self.zone_supplier_cards.is_empty()
    }

    pub(super) fn is_observer_free(&self) -> bool {
        self.non_pt_observer_sources.is_empty() && self.is_static_free()
    }

    pub(super) fn is_sba_safe(&self) -> bool {
        self.sba_unsafe_sources.is_empty()
            && self.base_power_toughness.all.is_empty()
            && self.is_static_free()
    }

    pub(super) fn is_vanilla_combat(&self) -> bool {
        self.keyworded_permanents.is_empty() && self.is_static_free()
    }

    pub(super) fn is_no_activated_permanents(&self) -> bool {
        self.activated_permanents.is_empty() && self.is_static_free()
    }

    pub(super) fn is_layer7_anthems_empty(&self) -> bool {
        matches!(self.layer7_anthems, Some(Layer7AnthemSlice::Empty))
    }

    pub(super) fn is_no_non_battlefield_triggers(&self) -> bool {
        self.non_battlefield_trigger_objects.is_empty()
    }

    pub(super) fn recompute_summaries(
        &mut self,
        state: &MagicState,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) {
        if self.is_static_free() {
            self.layer7_anthems =
                anthems::summarize_layer7_anthems(state, catalog, &self.sources.all);
            self.trigger_mask =
                anthems::compute_trigger_mask(state, catalog, &self.non_pt_observer_sources);
            self.simple_zone_change_triggers_only = anthems::is_simple_zone_change_triggers_only(
                state,
                catalog,
                rules,
                &self.non_pt_observer_sources,
            );
        } else {
            self.layer7_anthems = None;
            self.trigger_mask = u32::MAX;
            self.simple_zone_change_triggers_only = false;
        }
    }

    fn sources(&self, scope: StaticContributionSourceScope) -> &[ObjectId] {
        match scope {
            StaticContributionSourceScope::All => &self.sources.all,
            StaticContributionSourceScope::Control => &self.control.all,
            StaticContributionSourceScope::BasePowerToughness => &self.base_power_toughness.all,
            StaticContributionSourceScope::BeforePowerToughness => &self.before_power_toughness.all,
            StaticContributionSourceScope::LandManaProduction => &self.land_mana_production.all,
        }
    }

    fn build_base_candidates(
        state: &MagicState,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<Self, CharacteristicError> {
        let runtime = state
            .instances
            .runtime(game)
            .ok_or(CharacteristicError::UnknownObject)?;
        let command = runtime.state.shared_command_region();
        let mut sources = SourceCandidates::default();
        let mut before_power_toughness = SourceCandidates::default();
        let mut control = SourceCandidates::default();
        let mut base_power_toughness = SourceCandidates::default();
        let mut land_mana_production = SourceCandidates::default();
        let mut ability_removal_sources = Vec::new();
        let mut keyword_removal_sources = Vec::new();
        let mut keyword_grant_sources = SourceCandidates::default();
        let mut observer_sources = Vec::new();
        let mut non_pt_observer_sources = Vec::new();
        let mut static_rule_sources = Vec::new();
        let mut sba_unsafe_sources = Vec::new();
        let mut keyworded_permanents = Vec::new();
        let mut activated_permanents = Vec::new();
        let mut non_battlefield_trigger_objects = Vec::new();
        let mut zone_supplier_cards = Vec::new();
        let mut static_granters = Vec::new();
        let mut zone_reaching = Vec::new();
        let mut printed = printed::PrintedSourceCache::default();
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        let mut scanned = 0usize;
        for (object, value) in runtime.objects.iter_unordered() {
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            {
                scanned += 1;
            }
            let entry = printed.entry(state, catalog, rules, object, value)?;
            let (
                all,
                before,
                land_mana,
                base,
                removal,
                self_only,
                can_control,
                grants_static,
                reaches,
            ) = entry.scopes;
            if observers::candidate_for_object(state, catalog, rules, value, command) {
                observer_sources.push(object);
            }
            if observers::non_pt_observer_candidate(state, catalog, rules, object) {
                non_pt_observer_sources.push(object);
            }
            if observers::static_rule_candidate(state, catalog, rules, object) {
                static_rule_sources.push(object);
            }
            if observers::sba_unsafe_candidate(state, catalog, rules, object) {
                sba_unsafe_sources.push(object);
            }
            if anthems::permanent_has_combat_keywords(state, catalog, object) {
                keyworded_permanents.push(object);
            }
            if anthems::permanent_has_activated_ability(state, catalog, object) {
                activated_permanents.push(object);
            }
            if anthems::object_has_non_battlefield_trigger(state, game, catalog, object) {
                non_battlefield_trigger_objects.push(object);
            }
            if entry.supplies_from_a_zone {
                zone_supplier_cards.push(object);
            }
            if removal {
                ability_removal_sources.push(object);
            }
            let (removes, grants, self_grants) = entry.keyword_changes;
            if removes {
                keyword_removal_sources.push(object);
            }
            if grants {
                keyword_grant_sources.insert(object, self_grants);
            }
            if all {
                sources.insert(object, self_only);
            }
            if can_control {
                control.insert(object, self_only);
            }
            if before {
                before_power_toughness.insert(object, self_only);
            }
            if base {
                base_power_toughness.insert(object, self_only);
            }
            if land_mana {
                land_mana_production.insert(object, self_only);
            }
            if grants_static {
                static_granters.push(object);
            }
            if reaches {
                zone_reaching.push(object);
            }
        }
        observer_sources.sort_unstable();
        non_pt_observer_sources.sort_unstable();
        static_rule_sources.sort_unstable();
        sba_unsafe_sources.sort_unstable();
        keyworded_permanents.sort_unstable();
        activated_permanents.sort_unstable();
        non_battlefield_trigger_objects.sort_unstable();
        zone_supplier_cards.sort_unstable();
        ability_removal_sources.sort_unstable();
        keyword_removal_sources.sort_unstable();
        static_granters.sort_unstable();
        zone_reaching.sort_unstable();
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_static_contribution_source_index_build(scanned, sources.all.len());
        let mut built = Self {
            mutation: runtime.objects.static_mutation(),
            sources,
            before_power_toughness,
            control,
            base_power_toughness,
            land_mana_production,
            ability_removal_sources,
            keyword_removal_sources,
            keyword_grant_sources,
            observer_sources,
            non_pt_observer_sources,
            static_rule_sources,
            sba_unsafe_sources,
            keyworded_permanents,
            activated_permanents,
            non_battlefield_trigger_objects,
            layer7_anthems: None,
            simple_zone_change_triggers_only: false,
            trigger_mask: u32::MAX,
            zone_supplier_cards,
            static_granters,
            zone_reaching,
        };
        built.recompute_summaries(state, catalog, rules);
        Ok(built)
    }

    fn build_active_reference(
        state: &MagicState,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<Self, CharacteristicError> {
        let mut sources = SourceCandidates::default();
        let mut before_power_toughness = SourceCandidates::default();
        let mut control = SourceCandidates::default();
        let mut base_power_toughness = SourceCandidates::default();
        let mut land_mana_production = SourceCandidates::default();
        let mut ability_removal_sources = Vec::new();
        let mut keyword_removal_sources = Vec::new();
        let mut keyword_grant_sources = SourceCandidates::default();
        let mut observer_sources = Vec::new();
        let mut non_pt_observer_sources = Vec::new();
        let mut static_rule_sources = Vec::new();
        let mut sba_unsafe_sources = Vec::new();
        let mut keyworded_permanents = Vec::new();
        let mut activated_permanents = Vec::new();
        let mut non_battlefield_trigger_objects = Vec::new();
        let mut zone_supplier_cards = Vec::new();
        let mut static_granters = Vec::new();
        let mut zone_reaching = Vec::new();
        for (object, _) in state.objects_in_game(game) {
            let (
                all,
                before,
                land_mana,
                base,
                removal,
                self_only,
                can_control,
                grants_static,
                reaches,
            ) = active_static_contribution_scopes(state, catalog, rules, object)?;
            if observers::candidate(state, catalog, rules, object) {
                observer_sources.push(object);
            }
            if observers::non_pt_observer_candidate(state, catalog, rules, object) {
                non_pt_observer_sources.push(object);
            }
            if observers::static_rule_candidate(state, catalog, rules, object) {
                static_rule_sources.push(object);
            }
            if observers::sba_unsafe_candidate(state, catalog, rules, object) {
                sba_unsafe_sources.push(object);
            }
            if anthems::permanent_has_combat_keywords(state, catalog, object) {
                keyworded_permanents.push(object);
            }
            if anthems::permanent_has_activated_ability(state, catalog, object) {
                activated_permanents.push(object);
            }
            if anthems::object_has_non_battlefield_trigger(state, game, catalog, object) {
                non_battlefield_trigger_objects.push(object);
            }
            if targets::supplies_from_a_zone(state, catalog, object) {
                zone_supplier_cards.push(object);
            }
            if removal {
                ability_removal_sources.push(object);
            }
            let (removes, grants, self_grants) =
                targets::printed_keyword_changes(state, catalog, object);
            if removes {
                keyword_removal_sources.push(object);
            }
            if grants {
                keyword_grant_sources.insert(object, self_grants);
            }
            if all {
                sources.insert(object, self_only);
            }
            if can_control {
                control.insert(object, self_only);
            }
            if before {
                before_power_toughness.insert(object, self_only);
            }
            if base {
                base_power_toughness.insert(object, self_only);
            }
            if land_mana {
                land_mana_production.insert(object, self_only);
            }
            if grants_static {
                static_granters.push(object);
            }
            if reaches {
                zone_reaching.push(object);
            }
        }
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_static_contribution_source_reference_scan(
            state.objects_in_game(game).count(),
            sources.all.len(),
        );
        let mut built = Self {
            mutation: state
                .instances
                .runtime(game)
                .ok_or(CharacteristicError::UnknownObject)?
                .objects
                .static_mutation(),
            sources,
            before_power_toughness,
            control,
            base_power_toughness,
            land_mana_production,
            ability_removal_sources,
            keyword_removal_sources,
            keyword_grant_sources,
            observer_sources,
            non_pt_observer_sources,
            static_rule_sources,
            sba_unsafe_sources,
            keyworded_permanents,
            activated_permanents,
            non_battlefield_trigger_objects,
            layer7_anthems: None,
            simple_zone_change_triggers_only: false,
            trigger_mask: u32::MAX,
            zone_supplier_cards,
            static_granters,
            zone_reaching,
        };
        built.recompute_summaries(state, catalog, rules);
        Ok(built)
    }
}

impl MagicState {
    #[inline]
    pub fn copiable_control_source(
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        object: &super::ObjectState,
    ) -> Result<bool, CharacteristicError> {
        if !matches!(object.role, ObjectRole::Permanent(_)) {
            return Ok(false);
        }
        let abilities = super::room_doors::candidate_ability_ids(object, catalog, rules)?;
        let (_, _, _, _, _, _, can_control, _, _) =
            ability_contribution_scopes(catalog, abilities.iter().copied())?;
        Ok(can_control)
    }
}

pub fn base_static_contribution_scopes(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Scopes, CharacteristicError> {
    let object_state = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?;
    if matches!(object_state.role, ObjectRole::Emblem { .. }) {
        return emblem_contribution_scopes(catalog, object_state);
    }
    if matches!(object_state.role, ObjectRole::Spell(_)) {
        return spell_contribution_scopes(state, catalog, rules, object_state);
    }
    if !matches!(
        object_state.role,
        ObjectRole::Permanent(_) | ObjectRole::ZoneCard
    ) || (matches!(object_state.role, ObjectRole::ZoneCard) && object_state.is_token())
    {
        return Ok((false, false, false, false, false, true, false, false, false));
    }
    // Candidate membership must not depend on mutable level or counter gates.
    // Evaluation filters these copiable abilities at the source's current band.
    let abilities = super::room_doors::candidate_ability_ids(object_state, catalog, rules)?;
    ability_contribution_scopes(
        catalog,
        zone_scoped_abilities(state, catalog, object_state, &abilities),
    )
}

fn active_static_contribution_scopes(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Scopes, CharacteristicError> {
    let object_state = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?;
    if matches!(object_state.role, ObjectRole::Emblem { .. }) {
        return emblem_contribution_scopes(catalog, object_state);
    }
    if matches!(object_state.role, ObjectRole::Spell(_)) {
        return spell_contribution_scopes(state, catalog, rules, object_state);
    }
    if !matches!(
        object_state.role,
        ObjectRole::Permanent(_) | ObjectRole::ZoneCard
    ) || (matches!(object_state.role, ObjectRole::ZoneCard) && object_state.is_token())
    {
        return Ok((false, false, false, false, false, true, false, false, false));
    }
    let current = super::derive_without_static(state, catalog, rules, object)?;
    ability_contribution_scopes(
        catalog,
        zone_scoped_abilities(state, catalog, object_state, &current.abilities),
    )
}

/// A spell supplies only the contributions that describe itself on the
/// stack (rule 113.6).
fn spell_contribution_scopes(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: &super::ObjectState,
) -> Result<Scopes, CharacteristicError> {
    let face_down = object
        .representation
        .card_like()
        .is_none_or(|card| card.face.face_down.is_some());
    if face_down || state.instances.get(object.game).is_none() {
        return Ok((false, false, false, false, false, true, false, false, false));
    }
    let abilities = super::characteristics::copiable_ability_ids(object, catalog, rules)?;
    ability_contribution_scopes(
        catalog,
        abilities.iter().copied().filter(|id| {
            catalog.ability(*id).is_some_and(|ability| {
                ability.static_contributions.iter().any(|contribution| {
                    let relation = contribution.selector.object_relation;
                    relation.zone_domain().is_some() && relation.describes_source_alone()
                })
            })
        }),
    )
}

/// An emblem has its printed abilities, and no effect changes them (114.5).
fn emblem_contribution_scopes(
    catalog: &DefinitionCatalog,
    object: &super::ObjectState,
) -> Result<Scopes, CharacteristicError> {
    let super::Representation::Emblem { definition, .. } = &object.representation else {
        return Err(CharacteristicError::UnknownObject);
    };
    let face = super::emblem::ability_face(catalog, *definition)
        .ok_or(CharacteristicError::UnknownFace)?;
    ability_contribution_scopes(catalog, face.abilities.iter().copied())
}

fn ability_contribution_scopes(
    catalog: &DefinitionCatalog,
    abilities: impl Iterator<Item = vizier_content_magic::AbilityDefId>,
) -> Result<Scopes, CharacteristicError> {
    let mut all = false;
    let mut before = false;
    let mut land_mana = false;
    let mut base = false;
    let mut removal = false;
    let mut self_only = true;
    let mut can_control = false;
    let mut grants_static = false;
    let mut reaches = false;
    for ability in abilities {
        let ability = catalog
            .ability(ability)
            .ok_or(CharacteristicError::UnknownAbility)?;
        for contribution in &ability.static_contributions {
            all = true;
            self_only &= contribution
                .selector
                .object_relation
                .describes_source_alone();
            let operations = catalog
                .static_operations(contribution.program)
                .map_err(|_| CharacteristicError::UnknownEffectOperation)?;
            can_control |= operations.iter().any(vizier_content_magic::changes_control);
            reaches |= reaches_beyond_permanents(contribution, operations);
            grants_static |= operations.iter().any(|operation| {
                matches!(operation, StaticOperation::GrantAbility { ordinal, .. }
                if catalog
                    .ability_on_owner(ability.owner, *ordinal)
                    .and_then(|id| catalog.ability(id))
                    .is_some_and(|granted| {
                        granted.kind == vizier_content_magic::AbilityKind::Static
                            && !granted.static_contributions.is_empty()
                    }))
            });
            removal |= operations.iter().any(|operation| {
                matches!(operation, StaticOperation::RemoveAllAbilities { .. })
                    || super::characteristics::removes_abilities_in_type_layer(operation)
            });
            // Exclude only operations known to affect numeric characteristics.
            // Mixed and unclassified programs remain candidates for earlier layers.
            before |= operations.iter().any(|operation| {
                !matches!(
                    operation,
                    StaticOperation::ModifyPowerToughness { keyword: None, .. }
                        | StaticOperation::ModifyAttachedPowerToughnessHalfControllerBasicLands(_)
                        | StaticOperation::ModifyAttachedPowerToughnessSnowLands
                        | StaticOperation::SetConstantBasePowerToughness { .. }
                        | StaticOperation::SetBasePowerToughnessByValue { .. }
                        | StaticOperation::SetBasePowerByValue { .. }
                        | StaticOperation::SetBaseToughnessByValue { .. }
                        | StaticOperation::SetConstantBasePower { .. }
                        | StaticOperation::SetConstantBaseToughness { .. }
                )
            });
            base |= operations.iter().any(|operation| {
                matches!(
                    operation,
                    StaticOperation::SetConstantBasePowerToughness { .. }
                        | StaticOperation::SetBasePowerToughnessByValue { .. }
                        | StaticOperation::SetBasePowerByValue { .. }
                        | StaticOperation::SetBaseToughnessByValue { .. }
                        | StaticOperation::SetConstantBasePower { .. }
                        | StaticOperation::SetConstantBaseToughness { .. }
                        | StaticOperation::AnimateBasicLand { .. }
                )
            });
            land_mana |= operations.iter().any(|operation| {
                matches!(
                    operation,
                    StaticOperation::LandManaProduction(_)
                        | StaticOperation::LandTapManaUnit(_)
                        | StaticOperation::ManaMultiplier(_)
                )
            });
        }
    }
    Ok((
        all,
        before,
        land_mana,
        base,
        removal,
        self_only,
        can_control,
        grants_static,
        reaches,
    ))
}

/// Whether a contribution can apply to an object other than its source that
/// is not a permanent, as the match of a spell or a card admits it.
fn reaches_beyond_permanents(
    contribution: &vizier_content_magic::StaticContribution,
    operations: &[StaticOperation],
) -> bool {
    use vizier_content_magic::{StaticObjectRelation, StaticZoneSubject};
    match contribution.selector.object_relation {
        StaticObjectRelation::InZones(domain) => {
            domain.zones.leaves_the_battlefield() && domain.subject != StaticZoneSubject::Source
        }
        StaticObjectRelation::SpellsCastBySourceController(_)
        | StaticObjectRelation::CardsInSourceControllerGraveyard => true,
        // A color that every object has, in every zone.
        StaticObjectRelation::Any => operations == [StaticOperation::AddSourceChosenColor],
        StaticObjectRelation::Source
        | StaticObjectRelation::OtherThanSource
        | StaticObjectRelation::Token
        | StaticObjectRelation::OtherTokenThanSource
        | StaticObjectRelation::Nontoken
        | StaticObjectRelation::OtherNontokenThanSource
        | StaticObjectRelation::AttachedToSource
        | StaticObjectRelation::ChosenCreatureType
        | StaticObjectRelation::PairedWithSource
        | StaticObjectRelation::ChosenObject
        | StaticObjectRelation::EnchantedByAnyAura
        | StaticObjectRelation::EquippedByAnyEquipment
        | StaticObjectRelation::ChosenColor => false,
    }
}

// A card outside the battlefield supplies an ability that states its zone
// (rule 113.6b). An ability of every zone supplies only its own card there.
// Ordinary battlefield statics in a hand or library are not index candidates.
fn zone_scoped_abilities<'a>(
    state: &MagicState,
    catalog: &'a DefinitionCatalog,
    object: &super::ObjectState,
    abilities: &'a [vizier_content_magic::AbilityDefId],
) -> impl Iterator<Item = vizier_content_magic::AbilityDefId> + 'a {
    let zone_card = matches!(object.role, ObjectRole::ZoneCard);
    let scope = zone_card
        .then(|| super::characteristics::static_source_scope(state, object))
        .flatten();
    abilities.iter().copied().filter(move |id| {
        !zone_card
            || catalog.ability(*id).is_some_and(|ability| {
                scope.is_some_and(|(zone, _)| {
                    ability.active_zones.zones.contains(&zone)
                        || (ability
                            .active_zones
                            .zones
                            .contains(&vizier_content_magic::AbilityZone::Any)
                            && ability.static_contributions.iter().any(|contribution| {
                                contribution
                                    .selector
                                    .object_relation
                                    .describes_source_alone()
                            }))
                })
            })
    })
}
