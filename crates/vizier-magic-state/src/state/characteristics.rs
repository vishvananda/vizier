#[path = "characteristics/chosen_colors.rs"]
mod chosen_colors;
#[path = "characteristics/copiable_abilities.rs"]
mod copiable_abilities;
#[path = "characteristics/double_faced.rs"]
mod double_faced;
use super::{
    CardSubstrate, Color, ComponentOwner, CopiableValues, CounterKindId, CurrentCharacteristics,
    DesignationKindId, Duration, EffectKindId, FaceState, GameInt, MagicState, ObjectReference,
    ObjectRole, ObjectState, Representation, RuleTag, TextWordSubstitution, Timestamp, TypedValue,
    VariableId,
};
pub use copiable_abilities::copiable_ability_ids;
pub use double_faced::{
    OtherFace, keep_both_faces, other_face_to_copy, token_has_two_faces, turn_over,
};
use std::collections::BTreeMap;
#[path = "characteristics/ability_grant.rs"]
mod ability_grant;
#[path = "characteristics/attached_attack_requirement.rs"]
mod attached_attack_requirement;
#[path = "characteristics/combat.rs"]
mod combat_membership;
use combat_membership::object_is_attacking;
use vizier_content_magic::{
    AbilityDefId, AbilityKind, AbilityZone, BasicLandType, CharacteristicExpression, ColorSet,
    DefinitionCatalog, KeywordAbilityId, ManaColor, NumberExpr, NumberVariable, StaticOperation,
    SubtypeId,
};
use vizier_core::{CheckedI64, ObjectId, PlayerId};
#[path = "characteristics/bestow.rs"]
mod bestow;
#[path = "characteristics/early_conditions.rs"]
mod early_conditions;
pub use bestow::BESTOW_CAST;
#[path = "characteristics/hone.rs"]
mod hone;
#[path = "characteristics/impending.rs"]
mod impending;
pub use impending::IMPENDING_CAST;
#[path = "characteristics/keyword_grant.rs"]
mod keyword_grant;
#[path = "characteristics/keyword_removal.rs"]
mod keyword_removal;
#[path = "characteristics/perpetual_layers.rs"]
mod perpetual_layers;
#[path = "characteristics/rules_grants.rs"]
mod rules_grants;
#[path = "characteristics/suspect.rs"]
mod suspect;
#[path = "characteristics/suspend_haste.rs"]
mod suspend_haste;
pub use suspend_haste::SUSPEND_CAST;
#[path = "characteristics/source_control.rs"]
mod source_control;
#[path = "characteristics/static_borrowed.rs"]
mod static_borrowed;
pub use static_borrowed::lent_once;
pub use static_borrowed::snapshot_activated_abilities;
#[path = "characteristics/static_borrowed_keywords.rs"]
mod static_borrowed_keywords;
mod static_borrowed_types;
#[cfg(feature = "test-support")]
pub mod static_contribution;
#[cfg(not(feature = "test-support"))]
mod static_contribution;
#[path = "characteristics/static_granted.rs"]
mod static_granted;
#[path = "characteristics/static_matching.rs"]
mod static_matching;
#[path = "characteristics/static_monarch_control.rs"]
mod static_monarch_control;
#[path = "characteristics/static_source_abilities.rs"]
mod static_source_abilities;
pub use land_types::drop_lost_land_mana;
pub use land_types::{
    removes_abilities_in_type_layer, substitute_basic_land_type, substitute_landwalk_keyword,
};
pub use static_contribution::grant_instance_count as static_grant_instance_count;
pub use static_contribution::{grant_sources as static_grant_sources, graveyard_materials};
pub use static_matching::source_scope as static_source_scope;
use static_matching::{
    matching_static_contributions, matching_static_contributions_for_scope, rule_contributions,
};
#[path = "characteristics/object_state.rs"]
mod object_state;
#[path = "characteristics/public_zone.rs"]
pub mod public_zone;
#[path = "characteristics/static_controller_scope.rs"]
mod static_controller_scope;
#[cfg(feature = "test-support")]
#[path = "characteristics/static_selector.rs"]
pub mod static_selector;
#[cfg(not(feature = "test-support"))]
#[path = "characteristics/static_selector.rs"]
mod static_selector;
#[path = "characteristics/static_zones.rs"]
mod static_zones;
pub use static_zones::zone_of as static_zone_of;
#[path = "characteristics/turn_record.rs"]
mod turn_record;
pub use object_state::{
    damaged_by_this_turn, damaged_player_this_turn, recorded_object_state, settled_object_state,
    turn_object_state,
};
pub use static_contribution::{
    active_player_chosen_color_count, controlled_snow_land_count, defending_player_for_attacker,
    object_characteristic_count, opponents_white_count, other_battlefield_subtype_count,
};
pub use static_selector::{is_modified, static_selector_matches};
#[path = "characteristics/combat_grants.rs"]
mod combat_grants;
#[path = "characteristics/required_blocking.rs"]
mod required_blocking;
pub use required_blocking::{
    goaders, may_be_goaded, required_block_instances, static_combat_requirements,
};
#[path = "characteristics/controller_counts.rs"]
pub mod controller_counts;
#[path = "characteristics/count_scaled.rs"]
mod count_scaled;
mod domain_count;
#[path = "characteristics/selected_count.rs"]
pub mod selected_count;
#[path = "characteristics/vivid.rs"]
pub mod vivid;
pub use domain_count::{count_for_player, count_for_source};
#[path = "characteristics/combat_state.rs"]
mod combat_state;
pub use attached_attack_requirement::attached_attack_requirement_objects;
pub use combat_grants::{
    ObjectQuality, ProtectionGrant, ProtectionQuality, blockable_only_by_permanent_types_or_color,
    blockable_only_by_walls, can_attack_as_though_haste, can_attack_as_though_no_defender,
    can_block_any_number, land_mana_changes, land_mana_productions, mana_multiplier,
    mana_multiplier_factors, must_be_blocked_by_all_able, must_be_blocked_by_all_flying,
    protection_grants,
};
#[path = "characteristics/static_restrictions.rs"]
mod static_restrictions;
pub use static_restrictions::{
    AttackLandSacrificeRequirement, TargetingRestriction, attach_only_to,
    attack_controller_mana_cost, attack_defender_mana_cost, attack_land_sacrifice_requirements,
    attacks_alone, aura_attachment_prohibited, block_controller_mana_cost,
    block_source_controller_charge, cant_attack_if_attacked_during_controllers_last_turn,
    cant_attack_source_controller, cant_be_blocked_by_colors, cant_be_blocked_by_permanent_types,
    combat_participation_restrictions, combat_participation_restrictions_for_player,
    controller_cannot_cast_spells_with_permanent_type,
    controller_change_to_other_player_prohibited, described_targeting_restrictions,
    ignored_hexproof_controllers, targeting_requires_combat_history, targeting_restrictions,
};
#[path = "characteristics/ability_instances.rs"]
mod ability_instances;
use ability_instances::granting_players;
#[path = "characteristics/aura_form.rs"]
mod aura_form;
#[path = "characteristics/captures.rs"]
mod captures;
pub use ability_instances::independent_grant_instance_count;
pub use ability_instances::independent_grant_instances;
#[path = "characteristics/effect_capture_shape.rs"]
mod effect_capture_shape;
#[path = "characteristics/effect_card_types.rs"]
mod effect_card_types;
#[path = "characteristics/supertype.rs"]
mod supertype;
#[path = "characteristics/type_change.rs"]
mod type_change;
use captures::{
    captured_basic_land_type, captured_color, captured_integer, captured_object, captured_player,
    singleton_color,
};
pub use effect_capture_shape::CharacteristicCaptureKind;
pub use type_change::{retain_subtypes_of, set_card_types};
mod errors;
pub use errors::{CharacteristicError, CharacteristicRuleError};
#[cfg(feature = "test-support")]
pub mod memo;
#[cfg(not(feature = "test-support"))]
mod memo;
mod query;
pub use query::CharacteristicQuery;
#[path = "characteristics/power_toughness.rs"]
mod power_toughness;
pub use power_toughness::PowerToughnessDelta;
#[path = "characteristics/effect_application.rs"]
mod effect_application;
#[cfg(not(feature = "test-support"))]
use effect_application::CharacteristicEffectApplication;
pub(super) use effect_application::apply_effects_tracking_control;
#[path = "characteristics/controller.rs"]
mod controller;
mod defined_choices;
#[path = "characteristics/mana_symbols.rs"]
mod mana_symbols;
pub use mana_symbols::own_mana_symbols;
#[path = "characteristics/max_speed.rs"]
mod max_speed;
#[path = "characteristics/permanent_condition.rs"]
#[cfg_attr(
    feature = "test-support",
    allow(dead_code, reason = "re-exported for test-support")
)]
pub mod permanent_condition;
#[path = "characteristics/permanent_set.rs"]
mod permanent_set;
pub use permanent_condition::{chosen_color, chosen_player, entry_choice};
#[path = "characteristics/condition_text.rs"]
pub mod condition_text;
#[cfg(feature = "test-support")]
pub use condition_text::assert_color_alternative_substitution;
pub use condition_text::substitute_permanent_condition;
#[cfg(feature = "test-support")]
pub use effect_application::CharacteristicEffectApplication;
#[cfg(feature = "test-support")]
pub use effect_card_types::{
    apply_captured_card_type_change, apply_selected_card_types,
    selected_tests as effect_card_types_selected_tests,
};
#[cfg(feature = "test-support")]
pub use layer_order::{ApplicableEffectPart, order_effects};
#[cfg(feature = "test-support")]
pub use permanent_condition::{controller_hand_empty, controller_life_at_most};
pub use permanent_set::{
    PermanentSetCharacteristics, derive_before_abilities, derive_before_power_toughness,
    derive_before_power_toughness_without_static, derive_for_guard,
};
#[cfg(feature = "test-support")]
pub use supertype::apply as apply_supertype_effect;
#[cfg(feature = "test-support")]
pub use type_change::apply_card_type_change;
#[path = "characteristics/land_types.rs"]
mod land_types;
#[path = "characteristics/layer_order.rs"]
mod layer_order;
#[path = "characteristics/reconfigure.rs"]
pub mod reconfigure;
#[path = "characteristics/unmodified.rs"]
mod unmodified;
pub use controller::derive_controller_since;
pub use controller::player_is_playing;
#[path = "characteristics/operation.rs"]
mod operation;
pub use operation::CharacteristicEffectOperation;
#[derive(Debug, Clone, Default)]
pub struct CharacteristicRules {
    #[doc(hidden)]
    pub daybound: Option<KeywordAbilityId>,
    /// A card of the pack can put a hone counter.
    #[doc(hidden)]
    pub hone: bool,
    /// True when the pack contains no Room cards (safe default `false` for tests).
    #[doc(hidden)]
    pub no_rooms: bool,
    #[doc(hidden)]
    pub land_type: Option<vizier_content_magic::CardTypeId>,
    /// Cold evaluator and pack-index callbacks attached by the game engine.
    #[doc(hidden)]
    pub rule_host: Option<std::sync::Arc<dyn crate::StateRuleHost>>,
    counter_deltas: BTreeMap<CounterKindId, PowerToughnessDelta>,
    designation_deltas: BTreeMap<DesignationKindId, PowerToughnessDelta>,
    face_down_values: BTreeMap<RuleTag, CopiableValues>,
    effect_operations: BTreeMap<EffectKindId, CharacteristicEffectOperation>,
    #[doc(hidden)]
    pub basic_land_types: BTreeMap<BasicLandType, (SubtypeId, AbilityDefId)>,
}

impl PartialEq for CharacteristicRules {
    fn eq(&self, other: &Self) -> bool {
        self.daybound == other.daybound
            && self.hone == other.hone
            && self.no_rooms == other.no_rooms
            && self.land_type == other.land_type
            && self.counter_deltas == other.counter_deltas
            && self.designation_deltas == other.designation_deltas
            && self.face_down_values == other.face_down_values
            && self.effect_operations == other.effect_operations
            && self.basic_land_types == other.basic_land_types
    }
}

impl Eq for CharacteristicRules {}

impl CharacteristicRules {
    #[doc(hidden)]
    pub fn set_rule_host(&mut self, host: std::sync::Arc<dyn crate::StateRuleHost>) {
        self.rule_host = Some(host);
    }

    #[doc(hidden)]
    #[must_use]
    pub fn rule_host(&self) -> Option<&dyn crate::StateRuleHost> {
        self.rule_host.as_deref()
    }
    /// Declaration and cast history has no intrinsic effect on characteristics.
    /// A ruleset that assigns it a power/toughness delta needs derivation.
    #[inline]
    pub fn history_only(&self, kind: DesignationKindId) -> bool {
        matches!(
            kind,
            crate::state::COULD_ATTACK
                | crate::state::DECLARED_DEFENDER
                | crate::state::ATTACKED_PLAYER
                | crate::state::PLAYER_ATTACKED_DESIGNATION
                | crate::state::COMBAT_OPPONENTS_DESIGNATION
                | crate::state::SPECTACLE_ENTITLEMENT_DESIGNATION
                | crate::state::PROWL_ENTITLEMENT_DESIGNATION
                | crate::state::BLOCKED_SINCE_UPKEEP_DESIGNATION
                | crate::state::BLOCKED_THIS_TURN_DESIGNATION
                | crate::state::CAST_ORIGIN_DESIGNATION
                | crate::state::CASTING_MANA_DESIGNATION
        ) && (self.designation_deltas.is_empty() || !self.designation_deltas.contains_key(&kind))
    }

    /// Registers the characteristic contribution of one counter kind.
    ///
    /// # Errors
    ///
    /// Returns an error if the counter kind is already registered.
    pub fn register_counter_delta(
        &mut self,
        kind: CounterKindId,
        delta: PowerToughnessDelta,
    ) -> Result<(), CharacteristicRuleError> {
        insert_unique(&mut self.counter_deltas, kind, delta)
    }
    /// Registers the characteristic contribution of one designation kind.
    ///
    /// # Errors
    ///
    /// Returns an error if the designation kind is already registered.
    pub fn register_designation_delta(
        &mut self,
        kind: DesignationKindId,
        delta: PowerToughnessDelta,
    ) -> Result<(), CharacteristicRuleError> {
        insert_unique(&mut self.designation_deltas, kind, delta)
    }

    /// Registers the copiable values supplied by one face-down rule.
    ///
    /// # Errors
    ///
    /// Returns an error if the rule tag is already registered.
    pub fn register_face_down_values(
        &mut self,
        rule: RuleTag,
        values: CopiableValues,
    ) -> Result<(), CharacteristicRuleError> {
        insert_unique(&mut self.face_down_values, rule, values)
    }

    pub fn face_down_values(&self, rule: RuleTag) -> Option<&CopiableValues> {
        self.face_down_values.get(&rule)
    }

    /// Whether these are the listed characteristics of a face-down rule.
    pub fn is_face_down_values(&self, values: &CopiableValues) -> bool {
        self.face_down_values
            .values()
            .any(|listed| listed == values)
    }

    pub fn supports_face_down(&self, rule: RuleTag) -> bool {
        self.face_down_values.contains_key(&rule)
    }

    /// Registers the typed handler for a continuous-effect operation ID.
    ///
    /// # Errors
    ///
    /// Returns an error if the operation ID is already registered.
    pub fn register_effect_operation(
        &mut self,
        kind: EffectKindId,
        operation: CharacteristicEffectOperation,
    ) -> Result<(), CharacteristicRuleError> {
        insert_unique(&mut self.effect_operations, kind, operation)
    }

    /// Return the production typed reader for this registered operation.
    #[must_use]
    pub fn effect_operation(&self, kind: EffectKindId) -> Option<CharacteristicEffectOperation> {
        self.effect_operations.get(&kind).copied()
    }

    /// Registers the subtype and intrinsic mana ability for one basic land type.
    ///
    /// # Errors
    ///
    /// Returns an error if that basic land type is already registered.
    pub fn register_basic_land_type(
        &mut self,
        land_type: BasicLandType,
        subtype: SubtypeId,
        mana_ability: AbilityDefId,
    ) -> Result<(), CharacteristicRuleError> {
        insert_unique(
            &mut self.basic_land_types,
            land_type,
            (subtype, mana_ability),
        )
    }
}

fn insert_unique<K: Ord, V>(
    entries: &mut BTreeMap<K, V>,
    key: K,
    value: V,
) -> Result<(), CharacteristicRuleError> {
    if entries.insert(key, value).is_some() {
        Err(CharacteristicRuleError::DuplicateRegistration)
    } else {
        Ok(())
    }
}

/// Derives an object's current characteristics directly from authoritative
/// state and immutable definitions. The result is not cached.
///
/// # Errors
///
/// Returns an error for stale object or definition references, unsupported
/// runtime representations, invalid registered captures, or checked numeric
/// overflow.
pub fn derive_characteristics(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<CurrentCharacteristics, CharacteristicError> {
    CharacteristicQuery::reference(state, catalog, rules).derive(object_id)
}

/// As [`derive_characteristics`], shared with the memo: a reader that only
/// looks at the characteristics pays a reference count, never a copy.
///
/// # Errors
/// Returns the characteristic error of the derivation.
pub fn derive_characteristics_shared(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
    memo::derived(state, object_id, || {
        let mut query = CharacteristicQuery::reference(state, catalog, rules);
        derive_fresh(&mut query, object_id)
    })
}

// Share immutable condition results across callers without retaining derived
// characteristics or allowing a query to outlive its borrowed state.
fn derive_in_query(
    query: &mut CharacteristicQuery<'_>,
    object_id: ObjectId,
) -> Result<CurrentCharacteristics, CharacteristicError> {
    derive_in_query_shared(query, object_id).map(|current| (*current).clone())
}

/// The characteristics as the memo holds them: a hit is a reference count.
pub(super) fn derive_in_query_shared(
    query: &mut CharacteristicQuery<'_>,
    object_id: ObjectId,
) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
    memo::derived(query.state, object_id, || derive_fresh(query, object_id))
}

#[inline(never)]
fn derive_fresh(
    query: &mut CharacteristicQuery<'_>,
    object_id: ObjectId,
) -> Result<CurrentCharacteristics, CharacteristicError> {
    derive_fresh_kept(query, object_id, Derivation::Current)
}

/// The characteristics an object keeps past this turn: derived as the
/// current ones are, without the effects that end with the turn, its combat
/// or a step of it. When no retained effect expires with the turn, this is
/// identical to the current characteristics and reuses the memo directly.
pub(super) fn derive_settled_shared(
    query: &mut CharacteristicQuery<'_>,
    object_id: ObjectId,
) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
    let effects = query.state.effects();
    let has_turn_effect = !effects.is_empty()
        && effects
            .iter()
            .any(|(_, effect)| !lasts_past_this_turn(&effect.duration));
    if !has_turn_effect {
        let shared = derive_in_query_shared(query, object_id)?;
        if memo::verifying() {
            memo::check(
                "settled characteristics",
                &*shared,
                &derive_fresh_kept(query, object_id, Derivation::Settled)?,
            );
        }
        return Ok(shared);
    }
    derive_fresh_kept(query, object_id, Derivation::Settled).map(std::sync::Arc::new)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Derivation {
    Current,
    Settled,
    ThroughBase,
}

/// Read a candidate's base power and toughness for a layer 7c count.
/// Stop before any modifier, even if the candidate is the object receiving
/// the modifier itself. A partial derivation must never enter the final memo.
///
/// # Errors
/// Returns the characteristic error of a layer through 7b.
pub fn derive_base_power_toughness(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<(i64, i64), CharacteristicError> {
    let mut query = CharacteristicQuery::reference(state, catalog, rules);
    let current = derive_fresh_kept(&mut query, object_id, Derivation::ThroughBase)?;
    Ok(current.base_power_toughness())
}

fn derive_fresh_kept(
    query: &mut CharacteristicQuery<'_>,
    object_id: ObjectId,
    derivation: Derivation,
) -> Result<CurrentCharacteristics, CharacteristicError> {
    let (state, catalog, rules) = (query.state, query.catalog, query.rules);
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    super::profile::record_characteristic_derivation();
    let object = state
        .objects()
        .get(object_id)
        .ok_or(CharacteristicError::UnknownObject)?;
    let mut current = base_characteristics(object, catalog, rules)?;
    current.controller = current
        .controller
        .or_else(|| crate::state::variant_deck::face_up_controller(state, catalog, object_id));
    defined_choices::apply(state, object_id, catalog, rules, &mut current)?;
    if !memo::verifying() {
        if unmodified::applies(query, object, &current)? {
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            super::profile::record_unmodified_characteristic_derivation();
            power_toughness::finish(catalog, &mut current);
            return Ok(current);
        }
        // A base-value query stops at layer 7b, before any anthem.
        let base = Some((current.power, current.toughness));
        if derivation != Derivation::ThroughBase
            && unmodified::try_apply_layer7_anthems(
                query,
                object,
                derivation != Derivation::Settled,
                &mut current,
            )?
        {
            power_toughness::finish(catalog, &mut current);
            power_toughness::record_base(&mut current, base);
            return Ok(current);
        }
    }
    derive_modified_layers(query, object, object_id, derivation, current)
}

#[inline(never)]
fn derive_modified_layers(
    query: &mut CharacteristicQuery<'_>,
    object: &ObjectState,
    object_id: ObjectId,
    derivation: Derivation,
    mut current: CurrentCharacteristics,
) -> Result<CurrentCharacteristics, CharacteristicError> {
    let (state, catalog, rules) = (query.state, query.catalog, query.rules);
    bestow::apply(state, object_id, catalog, &mut current);
    impending::apply(state, object_id, catalog, &mut current);
    reconfigure::apply(state, object_id, catalog, &mut current);
    suspend_haste::apply(object, catalog, &mut current);
    let effect_application = CharacteristicEffectApplication {
        state,
        catalog,
        rules,
        object: object_id,
    };
    let include_turn_effects = derivation != Derivation::Settled;
    let mut effects = layer_order::ordered_applicable_effects_kept(state, object_id, |duration| {
        include_turn_effects || lasts_past_this_turn(duration)
    })?;
    apply_characteristic_defining_power_toughness(state, catalog, rules, object_id, &mut current)?;
    if derivation == Derivation::ThroughBase {
        use crate::state::{ContinuousLayer, PowerToughnessLayer};
        let set = ContinuousLayer::PowerToughness(PowerToughnessLayer::Set);
        effects.truncate(effects.partition_point(|effect| effect.layer <= set));
    }
    let mut base = None;
    let counter_boundary = effect_application.apply_with_static_base_before_counters(
        query,
        &effects,
        &mut current,
        include_turn_effects,
        &mut base,
    )?;
    if derivation == Derivation::ThroughBase {
        power_toughness::finish(catalog, &mut current);
        return Ok(current);
    }
    // A layer-7c modifier can depend on a keyword lost in layer 6.
    keyword_removal::apply(state, catalog, rules, object_id, &mut current, &effects);
    static_contribution::apply(
        query,
        object_id,
        &mut current,
        &effects,
        include_turn_effects,
    )?;
    apply_counters(object, rules, &mut current)?;
    hone::apply(state, catalog, rules, object_id, &mut current)?;
    apply_designations(object, rules, &mut current)?;
    if counter_boundary < effects.len() {
        effect_application.apply(&effects[counter_boundary..], &mut current, None)?;
    }
    power_toughness::finish(catalog, &mut current);
    power_toughness::record_base(&mut current, base);
    Ok(current)
}
pub use memo::{MemoEpoch, MemoVerification};
/// Derives again everything the memo remembers for `state`, each hit
/// checked against a fresh derivation, and returns how many entries were
/// checked: an entry stale but never read is found here.
///
/// # Panics
///
/// Panics on a stale entry, as the verification guard does.
#[cfg(any(test, feature = "test-support"))]
pub fn verify_remembered(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
) -> usize {
    let _verification = MemoVerification::enter();
    let [
        derived,
        without_static,
        before_power_toughness,
        controllers,
        early_without_static,
    ] = memo::remembered_objects(state);
    let live = |object: &ObjectId| state.objects().get(*object).is_some();
    let mut checked = 0;
    for object in derived.iter().filter(|object| live(object)) {
        derive_characteristics_shared(state, catalog, rules, *object).expect("derivation");
        checked += 1;
    }
    for object in without_static.iter().filter(|object| live(object)) {
        derive_without_static(state, catalog, rules, *object).expect("derivation");
        checked += 1;
    }
    for object in before_power_toughness.iter().filter(|object| live(object)) {
        derive_before_power_toughness(state, catalog, rules, *object).expect("derivation");
        checked += 1;
    }
    for object in early_without_static.iter().filter(|object| live(object)) {
        derive_before_power_toughness_without_static(state, catalog, rules, *object)
            .expect("derivation");
        checked += 1;
    }
    for object in controllers.iter().filter(|object| live(object)) {
        controller::derive_controller_since(state, catalog, rules, *object).expect("derivation");
        checked += 1;
    }
    checked
}
pub use memo::{
    Change as MemoChange, Reads as MemoReads, Remembered, check as check_memo,
    invalidate as forget_derived, note_board_read, note_read, present_bound,
    remember_variable_range, variable_range, verifying as verifying_memos,
};

/// Derives only the current controller of a live object.
///
/// This follows continuous effects and the control phase of static
/// contributions, but skips later characteristic work that cannot change a
/// controller.
/// # Errors
///
/// Returns the same typed errors as full characteristic derivation for the
/// layers needed to determine control.
pub fn derive_controller(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<Option<PlayerId>, CharacteristicError> {
    derive_controller_since(state, catalog, rules, object_id).map(|(controller, _)| controller)
}

/// Captures the values another object copies from one live card-like object.
///
/// Copy effects and face-down rules are part of this snapshot. Counters,
/// designations, and later continuous effects are deliberately excluded.
///
/// # Errors
///
/// Returns a characteristic error when the object or its base definition is
/// unavailable, or when the object is not card-like.
pub fn derive_copiable_values(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<CopiableValues, CharacteristicError> {
    let object = state
        .objects()
        .get(object_id)
        .ok_or(CharacteristicError::UnknownObject)?;
    copiable_values_for_object(object, catalog, rules)
}

pub fn derive_without_static(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
    memo::derived_without_static(state, object_id, || {
        derive_without_static_fresh(state, catalog, rules, object_id)
    })
}

fn derive_without_static_fresh(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<CurrentCharacteristics, CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    super::profile::record_characteristic_derivation();
    let object = state
        .objects()
        .get(object_id)
        .ok_or(CharacteristicError::UnknownObject)?;
    let mut current = base_characteristics(object, catalog, rules)?;
    current.controller = current
        .controller
        .or_else(|| crate::state::variant_deck::face_up_controller(state, catalog, object_id));
    defined_choices::apply(state, object_id, catalog, rules, &mut current)?;
    bestow::apply(state, object_id, catalog, &mut current);
    impending::apply(state, object_id, catalog, &mut current);
    reconfigure::apply(state, object_id, catalog, &mut current);
    suspend_haste::apply(object, catalog, &mut current);
    let effect_application = CharacteristicEffectApplication {
        state,
        catalog,
        rules,
        object: object_id,
    };
    let effects = layer_order::ordered_applicable_effects(state, object_id)?;
    let counter_boundary =
        effect_application.apply_before_counter_sublayer(&effects, &mut current)?;
    apply_counters(object, rules, &mut current)?;
    hone::apply(state, catalog, rules, object_id, &mut current)?;
    apply_designations(object, rules, &mut current)?;
    if counter_boundary < effects.len() {
        effect_application.apply(&effects[counter_boundary..], &mut current, None)?;
    }
    Ok(current)
}

pub fn base_characteristics(
    object: &ObjectState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
) -> Result<CurrentCharacteristics, CharacteristicError> {
    let values = copiable_values_for_object(object, catalog, rules)?;
    let mut keywords = values.keywords;
    keywords.sort_unstable();
    keywords.dedup();
    let mut type_line = values.type_line;
    if !keywords.is_empty() {
        vizier_content_magic::apply_changeling(catalog, &mut type_line, &keywords);
    }
    let mut colors = values.colors;
    vizier_content_magic::apply_defined_characteristics(
        catalog,
        &values.abilities,
        &mut type_line,
        &mut colors,
    );
    let mut current = CurrentCharacteristics {
        name: values.name,
        colors,
        type_line,
        abilities: values.abilities,
        keywords,
        controller: role_controller(&object.role),
        power: values.power,
        toughness: values.toughness,
        base: None,
        loyalty: values.loyalty,
        defense: values.defense,
        text_substitutions: Vec::new(),
        mana_replacements: Vec::new(),
        landwalk_land_types: Vec::new(),
        landwalk_snow_land_types: Vec::new(),
    };
    count_permanent_numbers(object, &mut current);
    land_types::grant_basic_land_mana(catalog, rules, &mut current);
    super::room_doors::apply(object, catalog, &mut current);
    super::case::filter_abilities(object, catalog, &mut current);
    super::class_level::filter_abilities(object, catalog, &mut current);
    super::leveler::filter_abilities(object, catalog, &mut current);
    Ok(current)
}

pub fn copiable_values_for_object(
    object: &ObjectState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
) -> Result<CopiableValues, CharacteristicError> {
    match &object.representation {
        Representation::CardLike(card_like) => {
            values_for_card_like(card_like, catalog, rules, role_chosen_x(&object.role))
        }
        Representation::Ability { .. }
        | Representation::InherentAbility(_)
        | Representation::Emblem { .. } => Err(CharacteristicError::NoCardCharacteristics),
    }
}

/// The values that a copy of the object takes. Status is no copiable value
/// (rules 110.5 and 707.2): a flipped permanent gives those of its card as
/// it is printed, the unflipped ones.
pub fn values_to_copy(
    object: &ObjectState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
) -> Result<CopiableValues, CharacteristicError> {
    if let Representation::CardLike(card_like) = &object.representation
        && card_like.face.orientation == super::FaceOrientation::Flipped
        && card_like.face.face_down.is_none()
        && card_like.copy.is_none()
        && let Some(definition) = card_like.card_definition().and_then(|id| catalog.card(id))
        && definition.layout == vizier_content_magic::Layout::Flip
        && let [unflipped, _] = definition.faces.as_slice()
    {
        let mut card_like = card_like.clone();
        card_like.face.face = *unflipped;
        card_like.face.orientation = super::FaceOrientation::Normal;
        return values_for_card_like(&card_like, catalog, rules, role_chosen_x(&object.role));
    }
    copiable_values_for_object(object, catalog, rules)
}

fn values_for_card_like(
    card_like: &super::CardLikeRepresentation,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    chosen_x: Option<GameInt>,
) -> Result<CopiableValues, CharacteristicError> {
    // Face-down values are the copiable layer above an earlier copy effect.
    if let Some(rule) = card_like.face.face_down {
        return rules
            .face_down_values
            .get(&rule)
            .cloned()
            .ok_or(CharacteristicError::UnknownFaceDownRule);
    }
    if let Some(copy) = &card_like.copy {
        return Ok(copy.copiable.clone());
    }
    match &card_like.substrate {
        CardSubstrate::Opaque { .. } => card_like
            .face
            .face_down
            .and_then(|rule| rules.face_down_values.get(&rule).cloned())
            .ok_or(CharacteristicError::UnknownFaceDownRule),
        CardSubstrate::Components {
            arrangement: super::ComponentArrangement::Mutated { parts, .. },
            ..
        } => {
            if let Some(rule) = card_like.face.face_down {
                return rules
                    .face_down_values
                    .get(&rule)
                    .cloned()
                    .ok_or(CharacteristicError::UnknownFaceDownRule);
            }
            let mut top = parts
                .first()
                .ok_or(CharacteristicError::UnknownDefinition)?
                .clone();
            top.face = card_like.face.clone();
            let mut values = values_for_card_like(&top, catalog, rules, chosen_x)?;
            for part in parts.iter().skip(1) {
                let other = values_for_card_like(part, catalog, rules, chosen_x)?;
                values.abilities.extend(other.abilities);
                values.keywords.extend(other.keywords);
            }
            // The abilities of one object are sorted instances: a part under
            // another may hold the lower identities (rule 702.140e).
            values.abilities.sort_unstable();
            values.keywords.sort_unstable();
            values.keywords.dedup();
            Ok(values)
        }
        CardSubstrate::Components { definition, .. }
        | CardSubstrate::Virtual { definition, .. } => {
            values_for_card(catalog, *definition, &card_like.face, chosen_x)
        }
        CardSubstrate::Token {
            definition,
            creation_colors,
            creation_x,
            ..
        } => {
            let orientation = card_like.face.orientation;
            let size = creation_x.as_deref().copied();
            let creation_x = size.map(|size| CheckedI64::new(size.x));
            let mut values = values_for_token(catalog, *definition, orientation, creation_x)?;
            // Both numbers are copiable values (rule 707.2).
            if let Some(toughness) = size.and_then(|size| size.toughness) {
                values.toughness = Some(CheckedI64::new(toughness));
            }
            if orientation == super::FaceOrientation::Normal
                && let Some(colors) = creation_colors
            {
                values.colors = *colors;
            }
            Ok(values)
        }
    }
}

fn values_for_token(
    catalog: &DefinitionCatalog,
    definition: vizier_content_magic::TokenDefId,
    orientation: super::FaceOrientation,
    creation_x: Option<GameInt>,
) -> Result<CopiableValues, CharacteristicError> {
    let token = catalog
        .token(definition)
        .ok_or(CharacteristicError::TokenDefinitionUnavailable)?;
    let token = if orientation == super::FaceOrientation::Transformed {
        token
            .transform_into
            .and_then(|id| catalog.token(id))
            .ok_or(CharacteristicError::TokenDefinitionUnavailable)?
    } else {
        token
    };
    // A token of a named card can define its own power and toughness.
    let characteristic_defining = face_has_characteristic_count(catalog, &token.abilities)?;
    Ok(CopiableValues {
        mana_cost: catalog
            .cost(token.mana_cost)
            .filter(|cost| !cost.symbols.is_empty())
            .map(|_| token.mana_cost),
        name: token.name,
        colors: token.colors,
        type_line: token.type_line.clone(),
        abilities: token.abilities.iter().copied().collect(),
        keywords: token.keywords.iter().copied().collect(),
        // A token's X is the value that its creating instruction gave.
        power: evaluate_number(token.power.as_ref(), creation_x, characteristic_defining)?,
        toughness: evaluate_number(
            token.toughness.as_ref(),
            creation_x,
            characteristic_defining,
        )?,
        loyalty: evaluate_number(token.loyalty.as_ref(), creation_x, false)?,
        defense: None,
    })
}

fn values_for_card(
    catalog: &DefinitionCatalog,
    definition: vizier_content_magic::CardDefId,
    profile: &FaceState,
    chosen_x: Option<GameInt>,
) -> Result<CopiableValues, CharacteristicError> {
    // The card-like owner already handled copy and face-down layers.
    let values =
        copiable_abilities::PrintedValues::read(catalog, definition, profile.face, chosen_x)?;
    let face = values.face;
    Ok(CopiableValues {
        mana_cost: Some(face.mana_cost),
        name: face.name,
        colors: values.colors,
        type_line: face.type_line.clone(),
        abilities: face.abilities.iter().copied().collect(),
        keywords: face.keywords.iter().copied().collect(),
        power: values.power,
        toughness: values.toughness,
        loyalty: values.loyalty,
        defense: values.defense,
    })
}

/// Intrinsic face color before match effects, including Devoid's all-zone rule.
/// Color identity and printed mana cost remain separate facts.
///
/// # Errors
/// Refuses missing face or owning card definitions.
pub fn printed_face_colors(
    catalog: &DefinitionCatalog,
    face: vizier_content_magic::FaceDefId,
) -> Result<ColorSet, CharacteristicError> {
    let face = catalog.face(face).ok_or(CharacteristicError::UnknownFace)?;
    catalog
        .card(face.card)
        .ok_or(CharacteristicError::UnknownDefinition)?;
    let devoid = !face.keywords.is_empty()
        && catalog
            .registries
            .keywords
            .id_for("Devoid")
            .is_some_and(|keyword| face.keywords.contains(&keyword));
    let mut colors = if devoid {
        ColorSet::default()
    } else {
        face.colors
    };
    // A defining ability states the colors in every zone too (rule 604.3).
    vizier_content_magic::apply_defined_colors(catalog, &face.abilities, &mut colors);
    Ok(colors)
}

fn face_has_characteristic_count(
    catalog: &DefinitionCatalog,
    abilities: &[vizier_content_magic::AbilityDefId],
) -> Result<bool, CharacteristicError> {
    for ability in abilities {
        let ability = catalog
            .ability(*ability)
            .ok_or(CharacteristicError::UnknownAbility)?;
        for &program in &ability.programs.continuous {
            if matches!(
                catalog.static_operations(program),
                Ok([StaticOperation::DefinePowerToughness { .. }
                    | StaticOperation::DefinePowerToughnessByValue { .. }])
            ) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn evaluate_number(
    expression: Option<&NumberExpr>,
    chosen_x: Option<GameInt>,
    characteristic_defining: bool,
) -> Result<Option<GameInt>, CharacteristicError> {
    if matches!(expression, Some(NumberExpr::Variable(NumberVariable::Star)))
        && !characteristic_defining
    {
        return Ok(None);
    }
    expression
        .map(|value| evaluate_required_number(value, chosen_x, characteristic_defining))
        .transpose()
}

fn evaluate_required_number(
    expression: &NumberExpr,
    chosen_x: Option<GameInt>,
    characteristic_defining: bool,
) -> Result<GameInt, CharacteristicError> {
    match expression {
        NumberExpr::Constant(value) => Ok(CheckedI64::new(*value)),
        NumberExpr::Variable(NumberVariable::ChosenX) => {
            chosen_x.ok_or(CharacteristicError::MissingChosenValue)
        }
        NumberExpr::Variable(NumberVariable::Star) if characteristic_defining => {
            Ok(CheckedI64::ZERO)
        }
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Extension(
            vizier_content_magic::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | vizier_content_magic::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | vizier_content_magic::NumberQuery::ControlledPermanentColorCount
            | vizier_content_magic::NumberQuery::SelectedManaSymbols { .. }
            | vizier_content_magic::NumberQuery::ControlledBasicLandTypeCount
            | vizier_content_magic::NumberQuery::GraveyardCardTypeCount(_)
            | vizier_content_magic::NumberQuery::TimesKicked(_)
            | vizier_content_magic::NumberQuery::ControllerOpponentsAttackedThisCombat
            | vizier_content_magic::NumberQuery::ControllerAttackingCreatureCount
            | vizier_content_magic::NumberQuery::ControlledColoredCreaturesCount(_)
            | vizier_content_magic::NumberQuery::ControllerHandCardCount
            | vizier_content_magic::NumberQuery::ControllerCommanderColorCount
            | vizier_content_magic::NumberQuery::ControlledCreatureCount
            | vizier_content_magic::NumberQuery::AdditionalCostObjectPower
            | vizier_content_magic::NumberQuery::GrantingObjectCounterCount(_)
            | vizier_content_magic::NumberQuery::SourceCounterCount(_),
        ) => Err(CharacteristicError::MissingCharacteristicVariable),
        NumberExpr::Add(left, right) => {
            evaluate_required_number(left, chosen_x, characteristic_defining)?
                .checked_add(evaluate_required_number(
                    right,
                    chosen_x,
                    characteristic_defining,
                )?)
                .map_err(|_| CharacteristicError::NumericOverflow)
        }
        NumberExpr::Subtract(left, right) => {
            evaluate_required_number(left, chosen_x, characteristic_defining)?
                .checked_sub(evaluate_required_number(
                    right,
                    chosen_x,
                    characteristic_defining,
                )?)
                .map_err(|_| CharacteristicError::NumericOverflow)
        }
    }
}

fn apply_characteristic_defining_power_toughness(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    let mut definitions = Vec::new();
    if !current.abilities.iter().any(|id| {
        catalog.ability(*id).is_some_and(|ability| {
            ability.kind == AbilityKind::Static
                && ability.active_zones.zones.contains(&AbilityZone::Any)
        })
    }) {
        return Ok(());
    }
    let active = derive_before_power_toughness(state, catalog, rules, object)?;
    for ability_id in &active.abilities {
        let ability = catalog
            .ability(*ability_id)
            .ok_or(CharacteristicError::UnknownAbility)?;
        if ability.kind != AbilityKind::Static
            || !ability.active_zones.zones.contains(&AbilityZone::Any)
        {
            continue;
        }
        if ability.static_contributions.is_empty() {
            for &program in &ability.programs.continuous {
                let Ok([operation @ StaticOperation::DefinePowerToughness { .. }]) =
                    catalog.static_operations(program)
                else {
                    continue;
                };
                definitions.push((operation, None));
            }
            continue;
        }
        for contribution in &ability.static_contributions {
            if let Some(condition) = &contribution.condition
                && !characteristic_definition_condition_holds(state, object, current, condition)?
            {
                continue;
            }
            if catalog.program(contribution.program).is_none() {
                return Err(CharacteristicError::UnknownEffectOperation);
            }
            let Ok(
                [
                    operation @ (StaticOperation::DefinePowerToughness { .. }
                    | StaticOperation::DefinePowerToughnessByValue { .. }),
                ],
            ) = catalog.static_operations(contribution.program)
            else {
                continue;
            };
            definitions.push((operation, contribution.value));
        }
    }
    if !definitions.is_empty() {
        // A defined power or toughness counts the board.
        memo::note_board_read();
    }
    for (operation, value) in definitions {
        if let StaticOperation::DefinePowerToughnessByValue { power, toughness } = operation {
            let value = value.ok_or(CharacteristicError::UnknownEffectOperation)?;
            static_contribution::define_by_value(
                state, rules, object, value, *power, *toughness, current,
            )?;
            continue;
        }
        let StaticOperation::DefinePowerToughness { power, toughness } = operation else {
            return Err(CharacteristicError::UnknownEffectOperation);
        };
        let mut expression_values = BTreeMap::new();
        if let Some(power) = power {
            current.power = Some(evaluate_characteristic_expression(
                state,
                catalog,
                rules,
                object,
                power,
                &mut expression_values,
            )?);
        }
        if let Some(toughness) = toughness {
            current.toughness = Some(evaluate_characteristic_expression(
                state,
                catalog,
                rules,
                object,
                toughness,
                &mut expression_values,
            )?);
        }
    }
    Ok(())
}

fn characteristic_definition_condition_holds(
    state: &MagicState,
    object: ObjectId,
    current: &CurrentCharacteristics,
    condition: &vizier_content_magic::PermanentSetCondition,
) -> Result<bool, CharacteristicError> {
    let Some(scope) = condition.predicate.source_controller_turn else {
        return Err(CharacteristicError::UnknownEffectSelector);
    };
    if condition.negated
        || condition.quantifier != vizier_content_magic::PermanentSetQuantifier::AnyPermanent
        || condition.predicate.constrains_permanents()
    {
        return Err(CharacteristicError::UnknownEffectSelector);
    }
    let object_state = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?;
    // An inactive definition still depends on whose turn it is.
    memo::note_read(MemoReads::TURN_FLOW);
    let source_player = current.controller.or_else(|| card_owner(state, object));
    let active_player = state
        .active_or_enclosing_flow(object_state.game)
        .ok_or(CharacteristicError::UnknownObject)?
        .flow()
        .turn
        .player
        .active();
    let source_is_active = source_player.is_some() && source_player == active_player;
    Ok(match scope {
        vizier_content_magic::SourceControllerTurnScope::ActivePlayer => source_is_active,
        vizier_content_magic::SourceControllerTurnScope::NonActivePlayer => !source_is_active,
    })
}

fn evaluate_characteristic_expression(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    expression: &CharacteristicExpression,
    values: &mut BTreeMap<CharacteristicExpression, CheckedI64>,
) -> Result<CheckedI64, CharacteristicError> {
    if let Some(value) = values.get(expression) {
        return Ok(*value);
    }
    let value = match expression {
        CharacteristicExpression::Constant(value) => Ok(CheckedI64::new(*value)),
        CharacteristicExpression::Count(selector) => {
            object_characteristic_count(state, catalog, rules, object, *selector)
        }
        CharacteristicExpression::OtherBattlefieldSubtype(subtype) => {
            other_battlefield_subtype_count(state, catalog, rules, object, subtype)
        }
        CharacteristicExpression::StoredInteger { slot, default } => Ok(state
            .objects()
            .get(object)
            .map_or(CheckedI64::new(*default), |object| {
                object.stored_integer(*slot, CheckedI64::new(*default))
            })),
        CharacteristicExpression::EntryLifePaid => Ok(state
            .objects()
            .get(object)
            .map_or(CheckedI64::new(0), |object| {
                object.stored_integer(0, CheckedI64::new(0))
            })),
        CharacteristicExpression::Add(left, right) => {
            evaluate_characteristic_expression(state, catalog, rules, object, left, values)?
                .checked_add(evaluate_characteristic_expression(
                    state, catalog, rules, object, right, values,
                )?)
                .map_err(|_| CharacteristicError::NumericOverflow)
        }
        CharacteristicExpression::Subtract(left, right) => {
            evaluate_characteristic_expression(state, catalog, rules, object, left, values)?
                .checked_sub(evaluate_characteristic_expression(
                    state, catalog, rules, object, right, values,
                )?)
                .map_err(|_| CharacteristicError::NumericOverflow)
        }
    }?;
    values.insert(expression.clone(), value);
    Ok(value)
}

pub(super) fn card_owner(state: &MagicState, object: ObjectId) -> Option<PlayerId> {
    let card_like = state.objects().get(object)?.representation.card_like()?;
    if let Some(owner) = card_like.intrinsic_owner() {
        return Some(owner);
    }
    let component = state.components.get(*card_like.components().first()?)?;
    match component.owner {
        ComponentOwner::Player(player) => Some(player),
        ComponentOwner::Binding(binding) => state
            .owner_bindings
            .get(binding)
            .map(|binding| binding.effective_owner),
    }
}

/// The loyalty and the defense of a permanent are the numbers of its loyalty
/// and defense counters (rules 306.5c and 310.4c).
fn count_permanent_numbers(object: &ObjectState, current: &mut CurrentCharacteristics) {
    if !matches!(object.role, ObjectRole::Permanent(_)) {
        return;
    }
    let count = |kind| object.counters.get(&kind).copied().unwrap_or(GameInt::ZERO);
    if current.loyalty.is_some() {
        current.loyalty = Some(count(super::LOYALTY_COUNTER));
    }
    if current.defense.is_some() {
        current.defense = Some(count(super::DEFENSE_COUNTER));
    }
}

#[inline]
fn role_controller(role: &ObjectRole) -> Option<PlayerId> {
    match role {
        ObjectRole::Permanent(permanent) => Some(permanent.base_controller),
        ObjectRole::Spell(spell) => Some(spell.controller),
        ObjectRole::StackAbility(ability) => Some(ability.controller),
        ObjectRole::InherentAbility(ability) => Some(ability.controller),
        ObjectRole::Emblem { controller } => Some(*controller),
        ObjectRole::ZoneCard => None,
    }
}

fn role_chosen_x(role: &ObjectRole) -> Option<GameInt> {
    match role {
        ObjectRole::Spell(spell) => spell.cost.chosen_variables.get(&VariableId(0)).copied(),
        ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::Emblem { .. }
        | ObjectRole::ZoneCard => None,
    }
}

include!("characteristics/counter_designation.rs");

#[derive(Debug, Clone, PartialEq, Eq)]
struct MatchingStaticContribution<'a> {
    /// A bound of the selector that only the reader of the requirement can
    /// test, because it measures another object after every layer.
    bound: Option<Box<vizier_content_magic::SelectionPredicateDefinition>>,
    started_before_power_toughness: bool,
    excludes_creatures: bool,
    source: ObjectId,
    source_controller: PlayerId,
    source_ability: AbilityDefId,
    source_position: (u32, usize, usize),
    timestamp: Timestamp,
    operation: StaticOperation,
    selected_keyword: Option<KeywordAbilityId>,
    condition: Option<condition_text::StaticCondition<'a>>,
    /// The count program of the contribution, for an operation that uses it.
    value: Option<vizier_content_magic::StaticContributionValue>,
    /// A keyword that the recipient of a keyword grant must still have when
    /// layer 6 has applied its other effects (rule 613.8a).
    required_keyword: Option<static_matching::RequiredKeyword>,
}

pub fn substitute_static_operation(
    mut operation: StaticOperation,
    substitutions: &[TextWordSubstitution],
) -> StaticOperation {
    for substitution in substitutions {
        match *substitution {
            TextWordSubstitution::BasicLandType { from, to } => match &mut operation {
                StaticOperation::SetBasicLandType(land_type)
                | StaticOperation::SetNonbasicLandType(land_type)
                | StaticOperation::ReplaceBasicLandMana {
                    from: land_type, ..
                }
                | StaticOperation::ModifyAttachedPowerToughnessHalfControllerBasicLands(
                    land_type,
                ) if *land_type == from => *land_type = to,
                StaticOperation::ProtectionFromObjects { operands, .. } => {
                    for operand in operands {
                        if let vizier_content_magic::RuleOperand::Word(word) = operand
                            && *word == from.oracle_name()
                        {
                            to.oracle_name().clone_into(word);
                        }
                    }
                }
                _ => {}
            },
            TextWordSubstitution::Color { from, to } => {
                let from = runtime_color_to_mana(from);
                let to = runtime_color_to_mana(to);
                match &mut operation {
                    StaticOperation::AnimateBasicLand {
                        color: Some(color), ..
                    }
                    | StaticOperation::ProtectionFromColor { color, .. }
                    | StaticOperation::BlockableOnlyByPermanentTypesOrColor { color, .. }
                        if *color == from =>
                    {
                        *color = to;
                    }
                    StaticOperation::ProtectionFromObjects { quality, .. } => {
                        combat_grants::substitute_quality_color(quality, from, to);
                    }
                    StaticOperation::CantBeBlockedByColors(colors) => {
                        for color in colors {
                            if *color == from {
                                *color = to;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    operation
}

const fn runtime_color_to_mana(color: Color) -> ManaColor {
    match color {
        Color::White => ManaColor::White,
        Color::Blue => ManaColor::Blue,
        Color::Black => ManaColor::Black,
        Color::Red => ManaColor::Red,
        Color::Green => ManaColor::Green,
    }
}

/// Whether an effect under `duration` is still there once this turn is
/// over. What ends with the turn, its combat or one of its steps is not.
pub fn lasts_past_this_turn(duration: &Duration) -> bool {
    !matches!(
        duration,
        Duration::UntilEndOfTurn(_)
            | Duration::ForecastReveal { .. }
            | Duration::UntilEndOfCombat(_)
            | Duration::UntilNextStep { .. }
    )
}

pub fn duration_active(state: &MagicState, duration: &Duration) -> bool {
    match duration {
        // The event that an occurrence waits for removes the effect.
        Duration::Permanent | Duration::UntilOccurrence { .. } => true,
        Duration::ForecastReveal { source, scope } => {
            super::forecast_reveal::active(state, source, scope)
        }
        Duration::MiracleReveal { source, ability } => {
            super::miracle_reveal::active(state, source, *ability)
        }
        Duration::UntilEndOfTurn(reference) => state
            .instances
            .get(reference.game)
            .and_then(|instance| instance.flows.get(reference.flow))
            .is_some_and(|flow| flow.turn.turn == reference.turn),
        // A deadline grant applies from creation. The combat-end transition
        // removes it; combat need not have started when it is queried.
        Duration::UntilEndOfCombat(reference) => state
            .instances
            .get(reference.game)
            .and_then(|instance| instance.flows.get(reference.flow))
            .is_some_and(|flow| flow.turn.turn == reference.turn),
        Duration::UntilNextTurn {
            game,
            flow,
            player,
            created_during,
        } => state.instances.get(*game).is_some_and(|instance| {
            instance.flows.get(*flow).is_some_and(|flow| {
                !(flow.turn.turn > *created_during && flow.turn.player.active() == Some(*player))
            })
        }),
        Duration::DuringNextTurn {
            game,
            flow,
            player,
            created_during,
        } => state.instances.get(*game).is_some_and(|instance| {
            instance.flows.get(*flow).is_some_and(|flow| {
                flow.turn.turn > *created_during && flow.turn.player.active() == Some(*player)
            })
        }),
        Duration::UntilNextStep {
            game,
            flow,
            player,
            step,
            created_during,
        } => state.instances.get(*game).is_some_and(|instance| {
            instance.flows.get(*flow).is_some_and(|flow| {
                !(flow.turn.turn > *created_during
                    && flow.turn.player.active() == Some(*player)
                    && flow.turn.step.is_some_and(|current| {
                        // The end of combat step is inside its deadline.
                        current > *step || current == *step && *step != super::StepKind::EndOfCombat
                    }))
            })
        }),
        Duration::UntilControllerUntap(ObjectReference::Live(object))
        | Duration::WhileSource(ObjectReference::Live(object))
        | Duration::WhileSourceControlled(ObjectReference::Live(object)) => {
            state.objects().contains(*object)
        }
        Duration::UntilControllerUntap(ObjectReference::LastKnown(_))
        | Duration::WhileSource(ObjectReference::LastKnown(_))
        | Duration::WhileSourceControlled(ObjectReference::LastKnown(_))
        | Duration::WhileSourceRemainsTapped {
            source: ObjectReference::LastKnown(_),
            ..
        } => false,
        Duration::WhileSourceRemainsTapped {
            source: ObjectReference::Live(source),
            tap_state_epoch,
        } => state.objects().get(*source).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent)
                if permanent.tapped && permanent.tap_state_epoch == *tap_state_epoch)
        }),
        Duration::UntilEvent(event) => state.next_event.0 <= event.0,
        Duration::Uses(remaining) => remaining.get() > 0,
    }
}

include!("characteristics_captured_values.rs");
#[doc(hidden)]
pub fn apply_effect_operation(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    operation: CharacteristicEffectOperation,
    captures: &[TypedValue],
    object: ObjectId,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    if static_contribution::apply_lingering_effect_operation(
        state, catalog, operation, object, current,
    )? {
        return Ok(());
    }
    match operation {
        CharacteristicEffectOperation::BecomeAura => aura_form::apply(catalog, current),
        CharacteristicEffectOperation::BecomeNonAura => aura_form::remove(catalog, current),
        CharacteristicEffectOperation::CopyValues => Ok(()),
        CharacteristicEffectOperation::RemoveAbility { ability_capture } => {
            let Some(TypedValue::AbilityDefinition(ability)) = captures.get(ability_capture) else {
                return Err(CharacteristicError::InvalidEffectCapture);
            };
            if let Ok(index) = current.abilities.binary_search(ability) {
                current.abilities.remove(index);
            }
            Ok(())
        }
        operation @ CharacteristicEffectOperation::ChangeCapturedCardTypes { .. } => {
            effect_card_types::apply_captured_card_type_change(
                catalog, captures, object, current, operation,
            )
        }
        CharacteristicEffectOperation::AddCardType { .. }
        | CharacteristicEffectOperation::RemoveAllAbilities
        | CharacteristicEffectOperation::SetPowerToughnessToManaValue => {
            unreachable!("handled by lingering effect operations")
        }
        CharacteristicEffectOperation::SwitchPowerToughness { target_capture } => {
            if captured_object(captures, target_capture)? == object {
                std::mem::swap(&mut current.power, &mut current.toughness);
            }
            Ok(())
        }
        CharacteristicEffectOperation::SetPowerToughness {
            target_capture,
            power_capture,
            toughness_capture,
        } => {
            if captured_object(captures, target_capture)? == object {
                if let Some(power_capture) = power_capture {
                    current.power = Some(captured_integer(captures, power_capture)?);
                }
                if let Some(toughness_capture) = toughness_capture {
                    current.toughness = Some(captured_integer(captures, toughness_capture)?);
                }
            }
            Ok(())
        }
        CharacteristicEffectOperation::AddPowerToughness {
            target_capture,
            power_capture,
            toughness_capture,
        } => {
            if captured_object(captures, target_capture)? != object {
                return Ok(());
            }
            apply_scaled_delta(
                current,
                PowerToughnessDelta {
                    power: captured_integer(captures, power_capture)?,
                    toughness: captured_integer(captures, toughness_capture)?,
                },
                CheckedI64::new(1),
            )
        }
        CharacteristicEffectOperation::SetController {
            target_capture,
            controller_capture,
        } => {
            let recipient = captured_player(captures, controller_capture)?;
            if captured_object(captures, target_capture)? == object {
                controller::apply_control(state, object, current, recipient);
            }
            Ok(())
        }
        CharacteristicEffectOperation::SetCardName {
            target_capture,
            name_capture,
        } => {
            if captured_object(captures, target_capture)? == object {
                let Some(TypedValue::CardName(name)) = captures.get(name_capture) else {
                    return Err(CharacteristicError::InvalidEffectCapture);
                };
                current.name = *name;
            }
            Ok(())
        }
        CharacteristicEffectOperation::SetColors {
            target_capture,
            color_captures,
        } => chosen_colors::set_captured(captures, object, current, target_capture, color_captures),
        CharacteristicEffectOperation::AddColors {
            target_capture,
            color_captures,
        } => chosen_colors::add_captured(captures, object, current, target_capture, color_captures),
        CharacteristicEffectOperation::SetColor {
            target_capture,
            color_capture,
        } => set_captured_color(captures, object, current, target_capture, color_capture),
        CharacteristicEffectOperation::SetColorless { target_capture } => {
            if captured_object(captures, target_capture)? == object {
                current.colors = vizier_content_magic::ColorSet::default();
            }
            Ok(())
        }
        operation @ (CharacteristicEffectOperation::GrantKeyword { .. }
        | CharacteristicEffectOperation::RemoveKeyword { .. }) => {
            keyword_grant::apply(catalog, operation, captures, object, current)
        }
        operation @ (CharacteristicEffectOperation::GrantSupertype { .. }
        | CharacteristicEffectOperation::RemoveSupertype { .. }) => {
            supertype::apply(catalog, operation, captures, object, current)
        }
        CharacteristicEffectOperation::GrantLandTypeLandwalk {
            target_capture,
            land_type_capture,
            snow,
        } => grant_captured_land_type_landwalk(
            captures,
            object,
            current,
            target_capture,
            land_type_capture,
            snow,
        ),
        CharacteristicEffectOperation::GrantAbility {
            target_capture,
            ability_capture,
        }
        | CharacteristicEffectOperation::GrantAbilityWithSpending {
            target_capture,
            ability_capture,
            ..
        }
        | CharacteristicEffectOperation::GrantAbilityInstance {
            target_capture,
            ability_capture,
        } => captures::grant_ability(
            catalog,
            captures,
            target_capture,
            ability_capture,
            object,
            current,
            matches!(
                operation,
                CharacteristicEffectOperation::GrantAbilityInstance { .. }
                    | CharacteristicEffectOperation::GrantAbilityWithSpending { .. }
            ),
        ),
        CharacteristicEffectOperation::SetBasicLandType {
            target_capture,
            subtype,
            mana_ability,
        } => {
            if captured_object(captures, target_capture)? != object {
                return Ok(());
            }
            land_types::apply_basic_land_type(catalog, current, subtype, mana_ability);
            Ok(())
        }
        CharacteristicEffectOperation::SubstituteBasicLandType {
            target_capture,
            from_capture,
            to_capture,
        } => {
            if captured_object(captures, target_capture)? != object {
                return Ok(());
            }
            let from = captured_basic_land_type(captures, from_capture)?;
            let to = captured_basic_land_type(captures, to_capture)?;
            land_types::apply_basic_land_word(catalog, rules, current, from, to);
            current
                .text_substitutions
                .push(super::TextWordSubstitution::BasicLandType { from, to });
            Ok(())
        }
        CharacteristicEffectOperation::SubstituteColor {
            target_capture,
            from_capture,
            to_capture,
        } => {
            if captured_object(captures, target_capture)? != object {
                return Ok(());
            }
            let from = captured_color(captures, from_capture)?;
            let to = captured_color(captures, to_capture)?;
            current
                .text_substitutions
                .push(super::TextWordSubstitution::Color { from, to });
            Ok(())
        }
    }
}

pub use static_selector::is_enchanted_by_any_aura;
