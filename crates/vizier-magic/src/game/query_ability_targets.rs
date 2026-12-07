use super::{RulesQuery, TargetingContext, target_matches_with_context};
use crate::game::evaluator::RuntimeQueries;
use crate::state::{ObjectLocation, ObjectReference, ObjectRole, VariableId};
use std::collections::BTreeMap;
use vizier_content_magic::{BasicLandType, ExpansionCode, TargetGroupDefinition, TargetPredicate};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::RegionKind;

#[cfg(test)]
#[path = "query_target_filter_tests.rs"]
mod filter_tests;

pub(in crate::game) struct AbilityTargetQueries<'a> {
    pub observation: super::TargetObservation,
    pub query: RulesQuery<'a>,
    pub ability: vizier_content_magic::AbilityDefId,
    pub groups: &'a [TargetGroupDefinition],
    pub choices: &'a crate::state::StackChoices,
    pub source_controller: PlayerId,
    pub source: ObjectReference,
    pub variables: Option<&'a BTreeMap<VariableId, crate::state::GameInt>>,
}

impl RuntimeQueries for AbilityTargetQueries<'_> {
    fn target_object_reference(&self, object: ObjectId) -> ObjectReference {
        // Untargeted source effects can have a Target parameter. Recover only
        // the retained incarnation of that source for information queries.
        if let ObjectReference::LastKnown(id) = &self.source
            && self.query.object(object).is_none()
            && self
                .query
                .last_known(*id)
                .is_some_and(|known| known.object.id == object)
        {
            return ObjectReference::LastKnown(*id);
        }
        ObjectReference::Live(object)
    }

    fn declared_targets_all_illegal(&self) -> Option<bool> {
        // Validation also guards instructions that refer to untargeted
        // objects, such as tapping a trigger's source. An invalid operand can
        // skip that instruction, but only illegal declared targets can stop
        // the ability from resolving (CR 608.2b).
        Some(self.choices.targets().next().is_some() && self.all_selected_targets_illegal())
    }

    fn source_text_substitutions(&self) -> Vec<crate::state::TextWordSubstitution> {
        super::super::text_words::ability_substitutions(self.query, &self.source, self.ability)
    }

    fn death_arrivals_of_creatures_damaged_by_source(
        &self,
        source: &ObjectReference,
        maximum: u16,
    ) -> Option<Vec<ObjectReference>> {
        self.query
            .death_arrivals_of_creatures_damaged_by_source(source, maximum)
    }

    fn aura_can_attach(&self, aura: &ObjectReference, target: &ObjectReference) -> Option<bool> {
        RuntimeQueries::aura_can_attach(&self.query, aura, target)
    }
    fn resolving_source_counter_count(&self, counter: i64) -> Option<i64> {
        self.query
            .object_reference_counter_count(&self.source, counter)
    }
    fn attached_object(
        &self,
        source: &ObjectReference,
    ) -> crate::game::evaluator::RuntimeLookup<ObjectReference> {
        RuntimeQueries::attached_object(&self.query, source)
    }

    fn immediate_successor_in_region(
        &self,
        reference: &ObjectReference,
        region: ObjectLocation,
    ) -> crate::game::evaluator::RuntimeLookup<ObjectReference> {
        RuntimeQueries::immediate_successor_in_region(&self.query, reference, region)
    }
    fn continuous_capture_tags(
        &self,
        ability: vizier_content_magic::AbilityDefId,
    ) -> Option<std::collections::BTreeSet<u16>> {
        self.query.continuous_capture_tags(ability)
    }
    fn object_casting_mana_colors(&self, object: &ObjectReference) -> Option<i64> {
        Some(crate::game::mana_spent::source_payment(self.query, object).colors())
    }
    fn player_cards_drawn_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.query
            .player(player)
            .map(|player| player.turn_usage.cards_drawn.get())
    }
    fn library_top_shares_source_creature_type(
        &self,
        source: &ObjectReference,
        player: PlayerId,
    ) -> Option<bool> {
        crate::game::kinship::shares_top(self.query, source, player)
    }

    fn spell_mana_spent(&self, color: Option<vizier_content_magic::ManaColor>) -> Option<i64> {
        Some(crate::game::mana_spent::source_count(
            self.query,
            &self.source,
            color,
        ))
    }
    fn meld_candidates(
        &self,
        source: &ObjectReference,
        controller: PlayerId,
        ability: vizier_content_magic::AbilityDefId,
        attacking: bool,
    ) -> Option<Vec<ObjectReference>> {
        RuntimeQueries::meld_candidates(&self.query, source, controller, ability, attacking)
    }
    fn source_can_transform(&self, target: &crate::state::TargetRef) -> Option<bool> {
        crate::game::transform_guard::can_transform(self.query, target).ok()
    }
    fn spell_mana_colors_spent(&self) -> Option<i64> {
        Some(crate::game::converge::source_count(
            self.query,
            &self.source,
        ))
    }
    fn gift_was_promised(&self) -> Option<bool> {
        Some(self.choices.gift.recipient().is_some())
    }
    fn gift_recipient(&self) -> Option<PlayerId> {
        self.choices.gift.recipient()
    }
    fn spell_used_teamwork(&self) -> Option<bool> {
        Some(self.choices.teamwork_paid.is_paid())
    }
    fn spell_cast_during_own_main_phase(&self) -> Option<bool> {
        Some(self.choices.main_phase_caster == Some(self.source_controller))
    }
    fn spell_prowl_paid(&self) -> Option<bool> {
        Some(self.choices.prowl == crate::state::ProwlCost::Paid)
    }
    fn spell_was_kicked(&self) -> Option<bool> {
        Some(self.choices.times_kicked > 0)
    }
    fn target_is_legal(&self, target_spec: u32, target: &crate::state::TargetRef) -> bool {
        if target_spec == vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC {
            let (ObjectReference::Live(source), crate::state::TargetRef::Object(target)) =
                (&self.source, target)
            else {
                return false;
            };
            return source == target
                && self.query.player_is_playing(self.source_controller)
                && self.query.object(*source).is_some_and(|object| {
                    matches!(object.role, ObjectRole::Permanent(_))
                        && self.query.controller(*source) == Some(self.source_controller)
                });
        }
        if target_spec == vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC || self.groups.is_empty() {
            return RuntimeQueries::target_is_legal(&self.query, target_spec, target);
        }
        vizier_content_magic::opponent_target_groups::definition(self.groups, target_spec)
            .is_some_and(|group| {
                self.target_matches(group, target)
                    && crate::game::opponent_target_groups::legal(self.query, target_spec, target)
            })
    }

    fn selected_legal_targets(
        &self,
        ability: vizier_content_magic::AbilityDefId,
    ) -> Option<Vec<crate::state::TargetRef>> {
        if ability != self.ability {
            return None;
        }
        vizier_engine::target_filter::filter(
            self,
            self.choices.target_groups.iter().map(Into::into),
        )
        .ok()
        .map(|filtered| filtered.into_targets().collect())
    }

    fn selected_legal_targets_in_group(
        &self,
        ability: vizier_content_magic::AbilityDefId,
        target_group: u16,
    ) -> Option<Vec<crate::state::TargetRef>> {
        if ability != self.ability {
            return None;
        }
        let selected = self
            .choices
            .target_groups
            .iter()
            .find(|selected| selected.restriction.0 == u32::from(target_group))?;
        vizier_engine::target_filter::filter(self, std::iter::once(selected.into()))
            .ok()
            .map(|filtered| filtered.into_targets().collect())
    }

    fn resolve_card_name(
        &self,
        hash: vizier_core::Hash256,
    ) -> Option<vizier_content_magic::CardNameId> {
        self.query.resolve_card_name(hash)
    }

    fn object_has_any_card_name(
        &self,
        object: &ObjectReference,
        names: &[vizier_content_magic::CardNameId],
    ) -> Option<bool> {
        self.query.object_has_any_card_name(object, names)
    }

    fn object_has_card_name(
        &self,
        object: &ObjectReference,
        name: vizier_content_magic::CardNameId,
    ) -> Option<bool> {
        RuntimeQueries::object_has_card_name(&self.query, object, name)
    }

    fn selected_target_division(
        &self,
        target: &crate::state::TargetRef,
        target_group: i64,
    ) -> Option<i64> {
        let target_group = u16::try_from(target_group).ok()?;
        let selected = self
            .choices
            .target_groups
            .iter()
            .find(|group| group.restriction.0 == u32::from(target_group))?;
        let target_index = selected.targets.iter().position(|value| value == target)?;
        let occurrence = crate::state::TargetOccurrenceId(u64::from(target_group));
        self.choices
            .divisions
            .iter()
            .find(|division| {
                division.occurrence == occurrence
                    && usize::from(division.target_index) == target_index
            })
            .map(|division| division.amount.get())
    }

    fn selected_target_division_total(
        &self,
        ability: vizier_content_magic::AbilityDefId,
        target_group: i64,
    ) -> Option<i64> {
        if ability != self.ability {
            return None;
        }
        let target_group = u16::try_from(target_group).ok()?;
        let occurrence = crate::state::TargetOccurrenceId(u64::from(target_group));
        self.choices
            .divisions
            .iter()
            .filter(|division| division.occurrence == occurrence)
            .try_fold(0_i64, |total, division| {
                total.checked_add(division.amount.get())
            })
    }

    fn object_controller(&self, object: &ObjectReference) -> Option<PlayerId> {
        RuntimeQueries::object_controller(&self.query, object)
    }

    fn object_owner(&self, object: &ObjectReference) -> Option<PlayerId> {
        RuntimeQueries::object_owner(&self.query, object)
    }

    fn current_object(
        &self,
        object: &ObjectReference,
    ) -> crate::game::evaluator::RuntimeLookup<ObjectReference> {
        RuntimeQueries::current_object(&self.query, object)
    }

    fn immediate_successor(
        &self,
        object: &ObjectReference,
    ) -> crate::game::evaluator::RuntimeLookup<ObjectReference> {
        RuntimeQueries::immediate_successor(&self.query, object)
    }

    fn target_owner(&self, target: &crate::state::TargetRef) -> Option<PlayerId> {
        let crate::state::TargetRef::Object(object) = target else {
            return None;
        };
        self.query
            .reference_owner(&self.target_object_reference(*object))
    }

    fn region(&self, kind: RegionKind, owner: Option<PlayerId>) -> Option<ObjectLocation> {
        RuntimeQueries::region(&self.query, kind, owner)
    }

    fn objects_in_region(
        &self,
        region: ObjectLocation,
    ) -> Option<crate::game::evaluator::RuntimeRegionObjects> {
        RuntimeQueries::objects_in_region(&self.query, region)
    }

    fn region_object_count(&self, region: ObjectLocation) -> Option<i64> {
        RuntimeQueries::region_object_count(&self.query, region)
    }

    fn object_can_move_to_region(
        &self,
        object: &ObjectReference,
        destination: ObjectLocation,
        controller: PlayerId,
    ) -> Option<bool> {
        RuntimeQueries::object_can_move_to_region(&self.query, object, destination, controller)
    }

    fn object_in_region(&self, object: &ObjectReference, region: ObjectLocation) -> Option<bool> {
        RuntimeQueries::object_in_region(&self.query, object, region)
    }

    fn object_has_permanent_type(
        &self,
        object: &ObjectReference,
        permanent_type: vizier_content_magic::PermanentType,
    ) -> Option<bool> {
        RuntimeQueries::object_has_permanent_type(&self.query, object, permanent_type)
    }

    fn object_has_basic_land_type(
        &self,
        object: &ObjectReference,
        land_type: BasicLandType,
    ) -> Option<bool> {
        let land_type =
            crate::game::text_words::basic_land_type(self.query, &self.source, land_type);
        RuntimeQueries::object_has_basic_land_type(&self.query, object, land_type)
    }

    fn object_has_any_region_card_type(
        &self,
        object: &ObjectReference,
        types: &[vizier_content_magic::RegionCardType],
    ) -> Option<bool> {
        self.query.object_has_any_region_card_type(object, types)
    }

    fn object_has_supertype(
        &self,
        object: &ObjectReference,
        supertype: vizier_content_magic::Supertype,
    ) -> Option<bool> {
        RuntimeQueries::object_has_supertype(&self.query, object, supertype)
    }

    fn object_has_color(
        &self,
        object: &ObjectReference,
        color: vizier_content_magic::ManaColor,
    ) -> Option<bool> {
        RuntimeQueries::object_has_color(&self.query, object, color)
    }

    fn object_has_any_colors(
        &self,
        object: &ObjectReference,
        colors: vizier_content_magic::ColorSet,
    ) -> Option<bool> {
        RuntimeQueries::object_has_any_colors(&self.query, object, colors)
    }

    fn object_has_keyword(
        &self,
        object: &ObjectReference,
        keyword: vizier_content_magic::GrantedKeyword,
    ) -> Option<bool> {
        RuntimeQueries::object_has_keyword(&self.query, object, keyword)
    }

    fn object_has_subtype_id(
        &self,
        object: &ObjectReference,
        subtype: vizier_content_magic::SubtypeId,
    ) -> Option<bool> {
        RuntimeQueries::object_has_subtype_id(&self.query, object, subtype)
    }
    fn object_has_subtype(&self, object: &ObjectReference, subtype: &str) -> Option<bool> {
        RuntimeQueries::object_has_subtype(&self.query, object, subtype)
    }

    fn objects_share_creature_type(
        &self,
        left: &ObjectReference,
        right: &ObjectReference,
    ) -> Option<bool> {
        self.query.objects_share_creature_type(left, right)
    }
    fn attachment_information(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.query.attachment_information(source)
    }
    fn enchantable_objects(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.query.enchantable_objects(source)
    }

    fn object_is_token(&self, object: &ObjectReference) -> Option<bool> {
        RuntimeQueries::object_is_token(&self.query, object)
    }

    fn object_was_created_by(
        &self,
        object: &ObjectReference,
        creator: &ObjectReference,
    ) -> Option<bool> {
        RuntimeQueries::object_was_created_by(&self.query, object, creator)
    }

    fn object_was_blocked_only_by_this_combat(
        &self,
        object: &ObjectReference,
        blocker: &ObjectReference,
    ) -> Option<bool> {
        RuntimeQueries::object_was_blocked_only_by_this_combat(&self.query, object, blocker)
    }

    fn object_has_original_expansion(
        &self,
        object: &ObjectReference,
        expansion: ExpansionCode,
    ) -> Option<bool> {
        RuntimeQueries::object_has_original_expansion(&self.query, object, expansion)
    }

    fn object_is_attacking(&self, object: &ObjectReference) -> Option<bool> {
        RuntimeQueries::object_is_attacking(&self.query, object)
    }

    fn object_is_blocking(&self, object: &ObjectReference) -> Option<bool> {
        RuntimeQueries::object_is_blocking(&self.query, object)
    }

    fn object_is_untapped(&self, object: &ObjectReference) -> Option<bool> {
        RuntimeQueries::object_is_untapped(&self.query, object)
    }

    fn object_is_suspended(&self, object: &ObjectReference) -> Option<bool> {
        RuntimeQueries::object_is_suspended(&self.query, object)
    }

    fn object_is_suspected(&self, object: &ObjectReference) -> Option<bool> {
        RuntimeQueries::object_is_suspected(&self.query, object)
    }

    fn object_is_tapped(&self, object: &ObjectReference) -> Option<bool> {
        RuntimeQueries::object_is_tapped(&self.query, object)
    }

    fn object_was_tapped_for_ability_this_turn(
        &self,
        object: &ObjectReference,
        ability_source: &ObjectReference,
    ) -> Option<bool> {
        RuntimeQueries::object_was_tapped_for_ability_this_turn(&self.query, object, ability_source)
    }

    fn object_is_snow(&self, object: &ObjectReference) -> Option<bool> {
        RuntimeQueries::object_is_snow(&self.query, object)
    }

    fn target_has_colors(
        &self,
        target: &crate::state::TargetRef,
        colors: &[vizier_content_magic::ManaColor],
    ) -> Option<bool> {
        RuntimeQueries::target_has_colors(&self.query, target, colors)
    }

    fn target_is_snow(&self, target: &crate::state::TargetRef) -> Option<bool> {
        RuntimeQueries::target_is_snow(&self.query, target)
    }

    fn related_objects(
        &self,
        object: &ObjectReference,
        relation_kind: vizier_rules::ObjectRelationKind,
    ) -> Option<Vec<ObjectReference>> {
        RuntimeQueries::related_objects(&self.query, object, relation_kind)
    }

    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        RuntimeQueries::players_in_turn_order(&self.query)
    }

    fn players_are_opponents(&self, left: PlayerId, right: PlayerId) -> Option<bool> {
        RuntimeQueries::players_are_opponents(&self.query, left, right)
    }

    fn targets_damaged_by_source(
        &self,
        source: &ObjectReference,
        controller: PlayerId,
    ) -> Option<Vec<crate::state::TargetRef>> {
        RuntimeQueries::targets_damaged_by_source(&self.query, source, controller)
    }

    fn object_dealt_damage_to_opponent_this_turn(
        &self,
        source: &ObjectReference,
        controller: PlayerId,
    ) -> Option<bool> {
        RuntimeQueries::object_dealt_damage_to_opponent_this_turn(&self.query, source, controller)
    }

    fn object_has_card_property(
        &self,
        object: &ObjectReference,
        property: vizier_rules::CardProperty,
    ) -> Option<bool> {
        RuntimeQueries::object_has_card_property(&self.query, object, property)
    }

    fn object_mana_value(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_mana_value(&self.query, object)
    }

    fn emerge_sacrifice_toughness(&self, object: &ObjectReference, otherwise: i64) -> Option<i64> {
        RuntimeQueries::emerge_sacrifice_toughness(&self.query, object, otherwise)
    }

    fn object_toughness(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_toughness(&self.query, object)
    }

    fn object_power(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_power(&self.query, object)
    }

    fn object_chosen_color(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_chosen_color(&self.query, object)
    }

    fn object_chosen_basic_land_type(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_chosen_basic_land_type(&self.query, object)
    }

    fn object_characteristic_count(&self, object: &ObjectReference, selector: i64) -> Option<i64> {
        RuntimeQueries::object_characteristic_count(&self.query, object, selector)
    }

    fn object_stored_integer(
        &self,
        object: &ObjectReference,
        slot: i64,
        default: i64,
    ) -> Option<i64> {
        RuntimeQueries::object_stored_integer(&self.query, object, slot, default)
    }

    fn ability_activations_this_turn(
        &self,
        object: &ObjectReference,
        ability: vizier_content_magic::AbilityDefId,
    ) -> Option<i64> {
        RuntimeQueries::ability_activations_this_turn(&self.query, object, ability)
    }

    fn player_opponents_attacked_this_combat(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::player_opponents_attacked_this_combat(&self.query, player)
    }
    fn player_attacked_this_turn(&self, player: PlayerId) -> Option<bool> {
        RuntimeQueries::player_attacked_this_turn(&self.query, player)
    }

    fn object_could_attack_this_turn(&self, object: &ObjectReference) -> Option<bool> {
        RuntimeQueries::object_could_attack_this_turn(&self.query, object)
    }

    fn object_attacked_this_turn(&self, object: &ObjectReference) -> Option<bool> {
        RuntimeQueries::object_attacked_this_turn(&self.query, object)
    }

    fn object_blocked_or_was_blocked_since_last_upkeep(
        &self,
        object: &ObjectReference,
        player: PlayerId,
    ) -> Option<bool> {
        RuntimeQueries::object_blocked_or_was_blocked_since_last_upkeep(&self.query, object, player)
    }

    fn active_player(&self) -> crate::game::evaluator::RuntimeLookup<PlayerId> {
        RuntimeQueries::active_player(&self.query)
    }

    fn object_acquired_by_this_turn(
        &self,
        object: &ObjectReference,
        player: PlayerId,
    ) -> Option<bool> {
        RuntimeQueries::object_acquired_by_this_turn(&self.query, object, player)
    }
    fn object_continuously_controlled_by_since_turn_start(
        &self,
        object: &ObjectReference,
        player: PlayerId,
    ) -> Option<bool> {
        RuntimeQueries::object_continuously_controlled_by_since_turn_start(
            &self.query,
            object,
            player,
        )
    }

    fn object_continuously_controlled_since_timestamp(
        &self,
        object: &ObjectReference,
        player: PlayerId,
        timestamp: i64,
    ) -> Option<bool> {
        RuntimeQueries::object_continuously_controlled_since_timestamp(
            &self.query,
            object,
            player,
            timestamp,
        )
    }

    fn objects_above_source_by_card_type_count(
        &self,
        source: &crate::state::TargetRef,
        permanent_types: &[vizier_content_magic::PermanentType],
    ) -> Option<i64> {
        RuntimeQueries::objects_above_source_by_card_type_count(
            &self.query,
            source,
            permanent_types,
        )
    }

    fn player_hand_size(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::player_hand_size(&self.query, player)
    }

    fn player_controls_own_commander(&self, player: PlayerId) -> Option<bool> {
        RuntimeQueries::player_controls_own_commander(&self.query, player)
    }

    fn player_speed(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::player_speed(&self.query, player)
    }

    fn player_life_total(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::player_life_total(&self.query, player)
    }

    fn controlled_permanent_color_count(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::controlled_permanent_color_count(&self.query, player)
    }

    fn controlled_basic_land_type_count(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::controlled_basic_land_type_count(&self.query, player)
    }

    fn controlled_basic_land_count(
        &self,
        player: PlayerId,
        land_type: BasicLandType,
    ) -> Option<i64> {
        let land_type =
            crate::game::text_words::basic_land_type(self.query, &self.source, land_type);
        RuntimeQueries::controlled_basic_land_count(&self.query, player, land_type)
    }

    fn controlled_snow_land_count(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::controlled_snow_land_count(&self.query, player)
    }

    fn player_controls_snow_swamp(&self, player: PlayerId) -> Option<bool> {
        RuntimeQueries::player_controls_snow_swamp(&self.query, player)
    }

    fn opponents_damage_this_turn(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::opponents_damage_this_turn(&self.query, player)
    }

    fn player_damage_this_turn(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::player_damage_this_turn(&self.query, player)
    }

    fn player_damage_by_permanent_type_this_turn(
        &self,
        player: PlayerId,
        permanent_type: vizier_content_magic::PermanentType,
    ) -> Option<i64> {
        RuntimeQueries::player_damage_by_permanent_type_this_turn(
            &self.query,
            player,
            permanent_type,
        )
    }

    fn controlled_creature_distinct_power_count(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::controlled_creature_distinct_power_count(&self.query, player)
    }
    fn owned_commanders_on_battlefield_or_command(
        &self,
        player: PlayerId,
    ) -> Option<Vec<ObjectReference>> {
        self.query
            .owned_commanders_on_battlefield_or_command(player)
    }

    fn controller_devotion(&self, player: PlayerId, color: i64) -> Option<i64> {
        RuntimeQueries::controller_devotion(&self.query, player, color)
    }

    fn controlled_creature_count(&self, player: PlayerId, subtype: i64) -> Option<i64> {
        RuntimeQueries::controlled_creature_count(&self.query, player, subtype)
    }

    fn controlled_creatures_power_at_least_count(
        &self,
        player: PlayerId,
        threshold: i64,
    ) -> Option<i64> {
        RuntimeQueries::controlled_creatures_power_at_least_count(&self.query, player, threshold)
    }

    fn controlled_creatures_with_counter_count(
        &self,
        player: PlayerId,
        counter: i64,
    ) -> Option<i64> {
        RuntimeQueries::controlled_creatures_with_counter_count(&self.query, player, counter)
    }

    fn object_reference_counter_count(
        &self,
        object: &crate::state::ObjectReference,
        counter_kind: i64,
    ) -> Option<i64> {
        self.query
            .object_reference_counter_count(object, counter_kind)
    }
    fn object_counter_kind_count(&self, object: vizier_core::ObjectId) -> Option<usize> {
        self.query.object_counter_kind_count(object)
    }

    fn object_counter_count(
        &self,
        target: &crate::state::TargetRef,
        counter_kind: i64,
    ) -> Option<i64> {
        crate::game::source_counter::ability_query_count(
            self.query,
            &self.source,
            target,
            counter_kind,
        )
    }

    fn player_gained_life_this_turn(&self, player: PlayerId) -> Option<bool> {
        self.query.player_gained_life_this_turn(player)
    }
    fn player_nonhand_spells_cast_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.query.player_nonhand_spells_cast_this_turn(player)
    }

    fn player_has_citys_blessing(&self, player: PlayerId) -> Option<bool> {
        self.query.player_has_citys_blessing(player)
    }

    fn player_celebration(&self, player: PlayerId) -> Option<bool> {
        self.query.player_celebration(player)
    }
    fn player_permanent_left_battlefield_this_turn(&self, player: PlayerId) -> Option<bool> {
        self.query
            .player_permanent_left_battlefield_this_turn(player)
    }
    fn void_condition(&self) -> Option<bool> {
        RuntimeQueries::void_condition(&self.query)
    }

    fn creatures_died_this_turn(&self) -> Option<i64> {
        RuntimeQueries::creatures_died_this_turn(&self.query)
    }

    fn target_controller(&self, target: &crate::state::TargetRef) -> Option<PlayerId> {
        RuntimeQueries::target_controller(&self.query, target)
    }

    fn target_matches_characteristics(
        &self,
        target: &crate::state::TargetRef,
        types: &[vizier_content_magic::PermanentType],
        colors: &[vizier_content_magic::ManaColor],
    ) -> Option<bool> {
        RuntimeQueries::target_matches_characteristics(&self.query, target, types, colors)
    }

    fn target_power(&self, target: &crate::state::TargetRef) -> Option<i64> {
        RuntimeQueries::target_power(&self.query, target)
    }

    fn target_toughness(&self, target: &crate::state::TargetRef) -> Option<i64> {
        RuntimeQueries::target_toughness(&self.query, target)
    }
}

#[cfg(test)]
#[path = "source_owner_redirection_tests.rs"]
mod source_owner_tests;

impl AbilityTargetQueries<'_> {
    /// CR 608.2b: check all selected groups before executing any instruction.
    pub(in crate::game) fn all_selected_targets_illegal(&self) -> bool {
        let result = vizier_engine::target::all_illegal(
            self.choices.target_groups.iter().flat_map(|group| {
                group
                    .targets
                    .iter()
                    .map(|target| (group.restriction, target))
            }),
            |(restriction, target)| {
                Ok::<_, std::convert::Infallible>(self.target_is_legal(restriction.0, target))
            },
        );
        match result {
            Ok(all_illegal) => all_illegal,
            Err(never) => match never {},
        }
    }

    fn target_matches(
        &self,
        definition: &TargetGroupDefinition,
        target: &crate::state::TargetRef,
    ) -> bool {
        if super::super::query_target_offers::excluded_announced_targets(
            Some(self.choices),
            &definition.predicate,
        )
        .contains(target)
        {
            return false;
        }
        // A tap-attachment cost locks the paid incarnation. Reattachment later
        // cannot change the exclusion expressed by that paid-cost composition.
        if let TargetPredicate::PermanentTypesOtherThanAttachedObject(types) = &definition.predicate
            && self
                .query
                .pack
                .catalog()
                .ability(self.ability)
                .is_some_and(|ability| {
                    ability.additional_costs.contains(
                        &vizier_content_magic::AdditionalCostDefinition::TapAttachedPermanent,
                    )
                })
            && let Some(paid) = self.choices.ordered_objects.first()
        {
            let excluded = match paid {
                ObjectReference::Live(id) => Some(*id),
                ObjectReference::LastKnown(id) => self
                    .query
                    .last_known(*id)
                    .map(|snapshot| snapshot.object.id),
            };
            if matches!(target, crate::state::TargetRef::Object(id) if Some(*id) == excluded) {
                return false;
            }
            return target_matches_with_context(
                self.query,
                &TargetPredicate::PermanentTypes(types.clone()),
                self.source_controller,
                &self.source,
                self.variables,
                target,
                TargetingContext::default(),
            );
        }
        let target_player = match &definition.predicate {
            TargetPredicate::TargetPlayerZoneCards {
                player_target_group,
                ..
            } => selected_target_player(self.choices, *player_target_group),
            _ => None,
        };
        if matches!(
            definition.predicate,
            TargetPredicate::TargetPlayerZoneCards { .. }
        ) && target_player.is_none()
        {
            return false;
        }
        let matching_target = match &definition.predicate {
            TargetPredicate::PermanentTypesMatchingTarget { target_group, .. }
            | TargetPredicate::PermanentOtherThanTarget { target_group }
            | TargetPredicate::PermanentTypesOtherThanTarget { target_group, .. }
            | TargetPredicate::CreatureWithoutSharedTypesWithTarget { target_group } => {
                selected_target_object(self.choices, *target_group)
            }
            _ => None,
        };
        let needs_single_target = match &definition.predicate {
            TargetPredicate::PermanentTypesMatchingTarget { .. }
            | TargetPredicate::PermanentOtherThanTarget { .. }
            | TargetPredicate::CreatureWithoutSharedTypesWithTarget { .. } => true,
            TargetPredicate::PermanentTypesOtherThanTarget { target_group, .. } => {
                vizier_content_magic::opponent_target_groups::definition(
                    self.groups,
                    u32::from(*target_group),
                )
                .is_none_or(|group| group.minimum == 1 && group.maximum == 1)
            }
            _ => false,
        };
        if needs_single_target && matching_target.is_none() {
            return false;
        }
        target_matches_with_context(
            self.query,
            &definition.predicate,
            self.source_controller,
            &self.source,
            self.variables,
            target,
            TargetingContext {
                observation: self.observation,
                gift_promised: self.choices.gift.recipient().is_some(),
                teamwork_paid: self.choices.teamwork_paid.is_paid(),
                target_player,
                matching_target,
                ..TargetingContext::default()
            },
        )
    }
}

fn selected_target_player(choices: &crate::state::StackChoices, group: u16) -> Option<PlayerId> {
    let selected = choices
        .target_groups
        .iter()
        .find(|selected| selected.restriction.0 == u32::from(group))?;
    match selected.targets.as_slice() {
        [crate::state::TargetRef::Player(player)] => Some(*player),
        _ => None,
    }
}

fn selected_target_object(
    choices: &crate::state::StackChoices,
    group: u16,
) -> Option<vizier_core::ObjectId> {
    let selected = choices
        .target_groups
        .iter()
        .find(|selected| selected.restriction.0 == u32::from(group))?;
    match selected.targets.as_slice() {
        [crate::state::TargetRef::Object(object)] => Some(*object),
        _ => None,
    }
}

impl<'a> vizier_engine::target_filter::Rules<crate::state::TargetRef> for AbilityTargetQueries<'a> {
    type Context = (u32, &'a TargetGroupDefinition);
    type Error = ();
    fn bind(
        &self,
        group: &vizier_engine::target_filter::GroupRef<'_, crate::state::TargetRef>,
    ) -> Result<Self::Context, ()> {
        let id = group.restriction.0;
        vizier_content_magic::opponent_target_groups::definition(self.groups, id)
            .map(|definition| (id, definition))
            .ok_or(())
    }
    fn legal(
        &self,
        definition: &Self::Context,
        target: &crate::state::TargetRef,
    ) -> Result<bool, ()> {
        Ok(self.target_matches(definition.1, target)
            && crate::game::opponent_target_groups::legal(self.query, definition.0, target))
    }
}
