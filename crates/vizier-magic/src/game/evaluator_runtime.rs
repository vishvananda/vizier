//! Runtime values and state queries consumed by verified rule programs.

use vizier_content_magic::{
    AbilityDefId, BasicLandType, ExpansionCode, GrantedKeyword, ManaColor, PermanentType,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{CardProperty, ObjectRelationKind, RegionKind, ValueType};

use crate::state::{ObjectLocation, ObjectReference, TargetRef};

#[path = "evaluator_region_objects.rs"]
mod region_objects;
pub(in crate::game) use RegionObjectKnowledge as RuntimeRegionObjects;
pub use region_objects::RegionObjectKnowledge;

pub(in crate::game) use crate::state::{
    EvaluationRegisterFile as RegisterFile, EvaluationValue as RuntimeValue,
};

impl RegisterFile {
    pub(super) fn new(verified_register_count: usize) -> Self {
        Self {
            values: vec![None; verified_register_count],
        }
    }

    pub(super) fn get(&self, register: u16) -> Option<&RuntimeValue> {
        self.values.get(usize::from(register))?.as_ref()
    }

    pub(super) fn insert(&mut self, register: u16, value: RuntimeValue) -> Option<RuntimeValue> {
        let index = usize::from(register);
        if index >= self.values.len() {
            // The verifier reports maximum simultaneously-live registers.
            // A valid program may use a sparse or branch-local index beyond
            // that count, so retain vector lookup while growing for that
            // verified namespace rather than falling back to a map.
            self.values.resize_with(index + 1, || None);
        }
        self.values[index].replace(value)
    }

    pub(super) fn remove(&mut self, register: u16) -> Option<RuntimeValue> {
        self.values.get_mut(usize::from(register))?.take()
    }
}

/// Absence is a known rules fact, not a substitute for unavailable recipient
/// information. Only a proven absence may invalidate dependent instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum RuntimeLookup<T> {
    Present(T),
    Absent,
    Unavailable,
}

impl<T> RuntimeLookup<T> {
    /// A complete native query may prove absence. Partial adapters must choose
    /// `Unavailable` when their input cannot establish whether a value exists.
    pub(in crate::game) fn from_complete(value: Option<T>) -> Self {
        value.map_or(Self::Absent, Self::Present)
    }
}

pub(in crate::game) trait RuntimeQueries {
    fn target_object_reference(&self, object: ObjectId) -> ObjectReference {
        ObjectReference::Live(object)
    }

    /// Complete declared target groups are authoritative when the program
    /// validates some targets directly and selects other groups separately.
    fn declared_targets_all_illegal(&self) -> Option<bool> {
        None
    }

    fn source_text_substitutions(&self) -> Vec<crate::state::TextWordSubstitution> {
        Vec::new()
    }

    fn death_arrivals_of_creatures_damaged_by_source(
        &self,
        _source: &ObjectReference,
        _maximum: u16,
    ) -> Option<Vec<ObjectReference>> {
        None
    }
    fn aura_can_attach(&self, _aura: &ObjectReference, _target: &ObjectReference) -> Option<bool> {
        None
    }
    fn resolving_source_counter_count(&self, _counter: i64) -> Option<i64> {
        None
    }
    fn continuous_capture_tags(
        &self,
        _ability: AbilityDefId,
    ) -> Option<std::collections::BTreeSet<u16>> {
        None
    }
    fn library_top_shares_source_creature_type(
        &self,
        _source: &ObjectReference,
        _player: PlayerId,
    ) -> Option<bool> {
        None
    }
    fn spell_mana_spent(&self, _color: Option<ManaColor>) -> Option<i64> {
        None
    }
    fn meld_candidates(
        &self,
        _source: &ObjectReference,
        _controller: PlayerId,
        _ability: AbilityDefId,
        _attacking: bool,
    ) -> Option<Vec<ObjectReference>> {
        None
    }
    fn source_can_transform(&self, _target: &TargetRef) -> Option<bool> {
        None
    }
    fn spell_mana_colors_spent(&self) -> Option<i64> {
        None
    }
    fn object_casting_mana_colors(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }
    fn player_cards_drawn_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn gift_was_promised(&self) -> Option<bool> {
        None
    }
    fn gift_recipient(&self) -> Option<PlayerId> {
        None
    }
    fn spell_used_teamwork(&self) -> Option<bool> {
        None
    }
    fn spell_cast_during_own_main_phase(&self) -> Option<bool> {
        None
    }
    fn spell_was_kicked(&self) -> Option<bool> {
        None
    }
    fn spell_prowl_paid(&self) -> Option<bool> {
        None
    }
    fn target_is_legal(&self, target_spec: u32, target: &TargetRef) -> bool;
    fn selected_legal_targets(&self, _ability: AbilityDefId) -> Option<Vec<TargetRef>> {
        None
    }
    fn selected_legal_targets_in_group(
        &self,
        _ability: AbilityDefId,
        _target_group: u16,
    ) -> Option<Vec<TargetRef>> {
        None
    }
    fn resolve_card_name(
        &self,
        _hash: vizier_core::Hash256,
    ) -> Option<vizier_content_magic::CardNameId> {
        None
    }
    fn object_has_any_card_name(
        &self,
        _object: &ObjectReference,
        _names: &[vizier_content_magic::CardNameId],
    ) -> Option<bool> {
        None
    }
    fn object_has_card_name(
        &self,
        _object: &ObjectReference,
        _name: vizier_content_magic::CardNameId,
    ) -> Option<bool> {
        None
    }
    fn selected_target_division(&self, _target: &TargetRef, _target_group: i64) -> Option<i64> {
        None
    }
    fn selected_target_division_total(
        &self,
        _ability: vizier_content_magic::AbilityDefId,
        _target_group: i64,
    ) -> Option<i64> {
        None
    }
    fn object_controller(&self, object: &ObjectReference) -> Option<PlayerId>;
    fn object_owner(&self, object: &ObjectReference) -> Option<PlayerId>;
    fn current_object(&self, _object: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        RuntimeLookup::Unavailable
    }
    fn attached_object(&self, _source: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        RuntimeLookup::Unavailable
    }
    fn immediate_successor_in_region(
        &self,
        _object: &ObjectReference,
        _region: ObjectLocation,
    ) -> RuntimeLookup<ObjectReference> {
        RuntimeLookup::Unavailable
    }
    fn target_owner(&self, target: &TargetRef) -> Option<PlayerId>;
    fn immediate_successor(&self, _object: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        RuntimeLookup::Unavailable
    }

    fn region(&self, kind: RegionKind, owner: Option<PlayerId>) -> Option<ObjectLocation>;
    fn objects_in_region(&self, _region: ObjectLocation) -> Option<RuntimeRegionObjects> {
        None
    }
    fn region_object_count(&self, region: ObjectLocation) -> Option<i64> {
        self.objects_in_region(region)?.count().map(i64::from)
    }
    fn object_in_region(&self, object: &ObjectReference, region: ObjectLocation) -> Option<bool> {
        self.objects_in_region(region)?.contains(object)
    }
    fn object_can_move_to_region(
        &self,
        _object: &ObjectReference,
        _destination: ObjectLocation,
        _controller: PlayerId,
    ) -> Option<bool> {
        None
    }

    fn object_has_permanent_type(
        &self,
        _object: &ObjectReference,
        _permanent_type: PermanentType,
    ) -> Option<bool> {
        None
    }
    fn object_has_any_region_card_type(
        &self,
        object: &ObjectReference,
        types: &[vizier_content_magic::RegionCardType],
    ) -> Option<bool> {
        for kind in types {
            let vizier_content_magic::RegionCardType::Permanent(kind) = kind else {
                return None;
            };
            if self.object_has_permanent_type(object, *kind)? {
                return Some(true);
            }
        }
        Some(false)
    }
    fn object_has_supertype(
        &self,
        _object: &ObjectReference,
        _supertype: vizier_content_magic::Supertype,
    ) -> Option<bool> {
        None
    }

    fn object_has_color(&self, _object: &ObjectReference, _color: ManaColor) -> Option<bool> {
        None
    }
    fn object_has_any_colors(
        &self,
        object: &ObjectReference,
        colors: vizier_content_magic::ColorSet,
    ) -> Option<bool> {
        if colors == vizier_content_magic::ColorSet::default() {
            return self.object_has_color(object, ManaColor::Colorless);
        }
        for color in ManaColor::ALL
            .into_iter()
            .filter(|color| colors.contains(*color))
        {
            if self.object_has_color(object, color)? {
                return Some(true);
            }
        }
        Some(false)
    }

    fn object_has_basic_land_type(
        &self,
        _object: &ObjectReference,
        _land_type: BasicLandType,
    ) -> Option<bool> {
        None
    }
    fn object_has_keyword(
        &self,
        _object: &ObjectReference,
        _keyword: GrantedKeyword,
    ) -> Option<bool> {
        None
    }
    fn object_has_subtype_id(
        &self,
        _object: &ObjectReference,
        _subtype: vizier_content_magic::SubtypeId,
    ) -> Option<bool> {
        None
    }
    fn object_has_subtype(&self, _object: &ObjectReference, _subtype: &str) -> Option<bool> {
        None
    }
    fn attachment_information(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.related_objects(source, ObjectRelationKind::Attachment)
    }
    fn enchantable_objects(&self, _source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        None
    }
    fn objects_share_creature_type(
        &self,
        _left: &ObjectReference,
        _right: &ObjectReference,
    ) -> Option<bool> {
        None
    }
    fn object_is_token(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_was_blocked_only_by_this_combat(
        &self,
        _object: &ObjectReference,
        _blocker: &ObjectReference,
    ) -> Option<bool> {
        None
    }

    fn object_was_created_by(
        &self,
        _object: &ObjectReference,
        _creator: &ObjectReference,
    ) -> Option<bool> {
        None
    }
    fn object_has_original_expansion(
        &self,
        _object: &ObjectReference,
        _expansion: ExpansionCode,
    ) -> Option<bool> {
        None
    }
    fn object_is_attacking(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_is_blocking(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_is_untapped(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_is_suspended(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }

    fn object_is_suspected(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }

    fn object_is_tapped(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_was_tapped_for_ability_this_turn(
        &self,
        _object: &ObjectReference,
        _ability_source: &ObjectReference,
    ) -> Option<bool> {
        None
    }

    fn object_is_snow(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }

    /// Reports whether a target object has any color in a color-bit mask.
    fn target_has_colors(&self, _target: &TargetRef, _colors: &[ManaColor]) -> Option<bool> {
        None
    }
    fn target_is_snow(&self, _target: &TargetRef) -> Option<bool> {
        None
    }
    fn related_objects(
        &self,
        _object: &ObjectReference,
        _relation_kind: ObjectRelationKind,
    ) -> Option<Vec<ObjectReference>> {
        None
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId>;
    fn opponent_of(&self, player: PlayerId) -> Option<PlayerId> {
        self.players_in_turn_order()
            .into_iter()
            .find(|candidate| *candidate != player)
    }
    fn opponents_at_least(&self, _player: PlayerId, _minimum: u16) -> Option<bool> {
        None
    }

    fn controlled_permanents_meet_threshold(
        &self,
        _incoming: ObjectId,
        _controller: PlayerId,
        _threshold: vizier_content_magic::EntryPermanentThreshold,
    ) -> Option<bool> {
        None
    }

    fn players_are_opponents(&self, _left: PlayerId, _right: PlayerId) -> Option<bool> {
        None
    }
    fn targets_damaged_by_source(
        &self,
        _source: &ObjectReference,
        _controller: PlayerId,
    ) -> Option<Vec<TargetRef>> {
        None
    }
    fn object_dealt_damage_to_opponent_this_turn(
        &self,
        source: &ObjectReference,
        controller: PlayerId,
    ) -> Option<bool> {
        self.targets_damaged_by_source(source, controller)
            .map(|targets| {
                targets
                    .iter()
                    .any(|target| matches!(target, TargetRef::Player(_)))
            })
    }
    fn target_has_keyword(&self, target: &TargetRef, keyword: GrantedKeyword) -> Option<bool> {
        let TargetRef::Object(object) = target else {
            return Some(false);
        };
        self.object_has_keyword(&ObjectReference::Live(*object), keyword)
    }
    fn object_has_card_property(
        &self,
        _object: &ObjectReference,
        _property: CardProperty,
    ) -> Option<bool> {
        None
    }

    fn object_mana_value(&self, object: &ObjectReference) -> Option<i64>;
    fn emerge_sacrifice_toughness(
        &self,
        _object: &ObjectReference,
        _otherwise: i64,
    ) -> Option<i64> {
        None
    }
    fn object_toughness(&self, object: &ObjectReference) -> Option<i64>;
    fn object_power(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }
    /// Mana-kind tag, or colorless when no color was recorded.
    fn object_chosen_color(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_chosen_basic_land_type(&self, object: &ObjectReference) -> Option<i64>;
    fn object_characteristic_count(&self, object: &ObjectReference, selector: i64) -> Option<i64>;
    fn object_other_controlled_subtype_count(
        &self,
        _object: &ObjectReference,
        _subtype: &str,
    ) -> Option<i64> {
        None
    }
    fn object_other_battlefield_subtype_count(
        &self,
        _object: &ObjectReference,
        _subtype: &str,
    ) -> Option<i64> {
        None
    }
    fn object_stored_integer(
        &self,
        _object: &ObjectReference,
        _slot: i64,
        _default: i64,
    ) -> Option<i64> {
        None
    }
    fn ability_activations_this_turn(
        &self,
        _object: &ObjectReference,
        _ability: AbilityDefId,
    ) -> Option<i64> {
        None
    }
    fn player_opponents_attacked_this_combat(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_attacked_this_turn(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn object_could_attack_this_turn(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_attacked_this_turn(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_blocked_or_was_blocked_since_last_upkeep(
        &self,
        _object: &ObjectReference,
        _player: PlayerId,
    ) -> Option<bool> {
        None
    }
    fn active_player(&self) -> RuntimeLookup<PlayerId> {
        RuntimeLookup::Unavailable
    }
    fn object_acquired_by_this_turn(
        &self,
        _object: &ObjectReference,
        _player: PlayerId,
    ) -> Option<bool> {
        None
    }
    fn object_continuously_controlled_by_since_turn_start(
        &self,
        _object: &ObjectReference,
        _player: PlayerId,
    ) -> Option<bool> {
        None
    }
    fn object_continuously_controlled_since_timestamp(
        &self,
        _object: &ObjectReference,
        _player: PlayerId,
        _timestamp: i64,
    ) -> Option<bool> {
        None
    }
    fn objects_above_source_by_card_type_count(
        &self,
        _source: &TargetRef,
        _permanent_types: &[PermanentType],
    ) -> Option<i64> {
        None
    }
    fn player_hand_size(&self, player: PlayerId) -> Option<i64> {
        let hand = self.region(RegionKind::Hand, Some(player))?;
        self.objects_in_region(hand)?.count().map(i64::from)
    }
    fn player_life_total(&self, player: PlayerId) -> Option<i64>;
    fn controlled_permanent_color_count(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn controlled_basic_land_type_count(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_controls_own_commander(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn player_speed(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn controlled_basic_land_count(
        &self,
        player: PlayerId,
        land_type: BasicLandType,
    ) -> Option<i64>;
    fn controlled_snow_land_count(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_controls_snow_swamp(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn opponents_damage_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_damage_this_turn(&self, player: PlayerId) -> Option<i64>;
    fn player_damage_by_permanent_type_this_turn(
        &self,
        _player: PlayerId,
        _permanent_type: PermanentType,
    ) -> Option<i64> {
        None
    }
    fn controlled_creature_distinct_power_count(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn owned_commanders_on_battlefield_or_command(
        &self,
        _player: PlayerId,
    ) -> Option<Vec<ObjectReference>> {
        None
    }

    fn controller_devotion(&self, _player: PlayerId, _color: i64) -> Option<i64> {
        None
    }

    fn controlled_creature_count(&self, _player: PlayerId, _subtype: i64) -> Option<i64> {
        None
    }

    fn controlled_creatures_power_at_least_count(
        &self,
        _player: PlayerId,
        _threshold: i64,
    ) -> Option<i64> {
        None
    }

    fn controlled_creatures_with_counter_count(
        &self,
        _player: PlayerId,
        _counter: i64,
    ) -> Option<i64> {
        None
    }

    fn object_reference_counter_count(
        &self,
        _object: &ObjectReference,
        _counter_kind: i64,
    ) -> Option<i64> {
        None
    }
    fn object_counter_count(&self, target: &TargetRef, counter_kind: i64) -> Option<i64>;
    fn departed_object_had_counters(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }

    fn object_counter_kind_count(&self, _object: ObjectId) -> Option<usize> {
        None
    }
    fn void_condition(&self) -> Option<bool> {
        None
    }

    fn creatures_died_this_turn(&self) -> Option<i64>;
    fn player_nonhand_spells_cast_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn player_has_citys_blessing(&self, _player: PlayerId) -> Option<bool> {
        None
    }

    fn player_celebration(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn player_gained_life_this_turn(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn player_permanent_left_battlefield_this_turn(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn target_controller(&self, target: &TargetRef) -> Option<PlayerId>;
    fn target_power(&self, target: &TargetRef) -> Option<i64>;
    fn target_toughness(&self, _target: &TargetRef) -> Option<i64> {
        None
    }
    fn target_matches_characteristics(
        &self,
        _target: &TargetRef,
        _types: &[PermanentType],
        _colors: &[vizier_content_magic::ManaColor],
    ) -> Option<bool> {
        None
    }
}

impl RuntimeValue {
    pub(crate) const fn value_type(&self) -> ValueType {
        match self {
            Self::Bool(_) => ValueType::Bool,
            Self::CardName(_) => ValueType::CardName,
            Self::Color(_) => ValueType::Color,
            Self::BasicLandType(_) => ValueType::BasicLandType,
            Self::DecisionOptions(_) | Self::CounterKindOptions(_) => ValueType::DecisionOptionSet,
            Self::CounterKind(_) => ValueType::CounterKind,
            Self::PendingChoice(kind) => kind.value_type(),
            Self::Int(_) => ValueType::Int,
            Self::Player(_) => ValueType::Player,
            Self::Ability(_) => ValueType::Ability,
            Self::Object(_) => ValueType::Object,
            Self::Region(_) => ValueType::Region,
            Self::TokenDefinition(_) => ValueType::Definition,
            Self::Duration(_) => ValueType::Duration,
            Self::ScheduleBoundary(_) => ValueType::ScheduleBoundary,
            Self::VoteDomain(_) => ValueType::VoteDomain,
            Self::EntryValueDomain(_) => ValueType::EntryValueDomain,
            Self::CapturedRule(_) => ValueType::CapturedRule,
            Self::CombatMembership(_) => ValueType::CombatMembership,
            Self::Target(_) => ValueType::Target,
            Self::TargetSet(_) => ValueType::TargetSet,
            Self::ObjectSet(_) => ValueType::ObjectSet,
            Self::PlayerSet(_) => ValueType::PlayerSet,
            Self::Subtype(_) | Self::CreatureType(_) => ValueType::Subtype,
            Self::DamageResult(_) | Self::ResolvedDamage(_) => ValueType::DamageResult,
        }
    }
}
