use super::{RulesQuery, TargetingContext, target_matches_with_context};
use crate::game::Target;
use crate::game::evaluator::{RuntimeLookup, RuntimeQueries};
use crate::game::query_target_relations as relations;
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
    /// What was legal as a resolution with several programs began. `None`
    /// tests the targets now.
    pub settled: Option<crate::game::resolution_evaluation::settled::SettledTargets<'a>>,
}

impl RuntimeQueries for AbilityTargetQueries<'_> {
    fn player_graveyard_card_count(&self, player: PlayerId) -> Option<i64> {
        self.query.player_graveyard_card_count(player)
    }

    fn control_exchange_possible(&self, objects: &[ObjectReference]) -> Option<bool> {
        crate::game::game_action::exchange_sides(self.query, objects)
            .ok()
            .map(|sides| sides.is_some())
    }

    fn resolving_controller(&self) -> Option<vizier_core::PlayerId> {
        Some(self.source_controller)
    }

    fn object_incarnation(&self, object: &ObjectReference) -> Option<ObjectId> {
        self.query.object_incarnation(object)
    }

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

    fn controlled_permanents_meet_threshold(
        &self,
        incoming: vizier_core::ObjectId,
        controller: PlayerId,
        threshold: vizier_content_magic::EntryPermanentThreshold,
    ) -> Option<bool> {
        RuntimeQueries::controlled_permanents_meet_threshold(
            &self.query,
            incoming,
            controller,
            threshold,
        )
    }

    fn departed_object_had_counters(&self, object: &crate::state::ObjectReference) -> Option<bool> {
        RuntimeQueries::departed_object_had_counters(&self.query, object)
    }

    fn plane_cards(&self, cards: &[ObjectReference]) -> Option<Vec<ObjectReference>> {
        RuntimeQueries::plane_cards(&self.query, cards)
    }

    fn entering_matches(
        &self,
        objects: &[ObjectReference],
        owners_control: bool,
        predicate: &vizier_rules::ObjectPredicate,
        inputs: &[crate::game::evaluator::PredicateInput<'_>],
        substitutions: &[crate::state::TextWordSubstitution],
    ) -> Option<Vec<ObjectReference>> {
        crate::game::entering_match::matching(
            &self.query,
            objects,
            (!owners_control).then_some(self.source_controller),
            predicate,
            inputs,
            substitutions,
        )
    }

    fn object_information(&self, reference: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        RuntimeQueries::object_information(&self.query, reference)
    }

    fn object_other_battlefield_subtype_count(
        &self,
        object: &ObjectReference,
        subtype: &str,
    ) -> Option<i64> {
        RuntimeQueries::object_other_battlefield_subtype_count(&self.query, object, subtype)
    }

    fn object_other_controlled_subtype_count(
        &self,
        object: &ObjectReference,
        subtype: &str,
    ) -> Option<i64> {
        RuntimeQueries::object_other_controlled_subtype_count(&self.query, object, subtype)
    }

    fn opponent_of(&self, player: PlayerId) -> Option<PlayerId> {
        RuntimeQueries::opponent_of(&self.query, player)
    }

    fn opponents_at_least(&self, player: PlayerId, minimum: u16) -> Option<bool> {
        RuntimeQueries::opponents_at_least(&self.query, player, minimum)
    }

    fn outside_game_choices(
        &self,
        player: PlayerId,
        predicate: &vizier_rules::ObjectPredicate,
        inputs: &[crate::game::evaluator::PredicateInput<'_>],
        substitutions: &[crate::state::TextWordSubstitution],
        also: &[ObjectReference],
    ) -> Option<Vec<crate::state::CardComponentId>> {
        RuntimeQueries::outside_game_choices(
            &self.query,
            player,
            predicate,
            inputs,
            substitutions,
            also,
        )
    }

    fn aura_can_attach(&self, aura: &ObjectReference, target: &ObjectReference) -> Option<bool> {
        RuntimeQueries::aura_can_attach(&self.query, aura, target)
    }
    fn object_can_host(
        &self,
        host: &ObjectReference,
        attachment: &ObjectReference,
    ) -> Option<bool> {
        RuntimeQueries::object_can_host(&self.query, host, attachment)
    }
    fn ability_action_untaken(&self, ability: vizier_content_magic::AbilityDefId) -> Option<bool> {
        Some(!crate::game::trigger_once_each_turn::action_taken(
            self.query,
            &self.source,
            self.source_controller,
            ability,
        ))
    }
    fn resolving_damage_until_lethal(&self, target: &crate::state::TargetRef) -> Option<i64> {
        RuntimeQueries::damage_until_lethal(&self.query, target, &self.source)
    }
    fn resolving_source_counter_count(&self, counter: i64) -> Option<i64> {
        self.query
            .object_reference_counter_count(&self.source, counter)
    }
    fn sacrificeable(
        &self,
        objects: &[ObjectReference],
    ) -> crate::game::evaluator::RuntimeLookup<Vec<ObjectReference>> {
        RuntimeQueries::sacrificeable(&self.query, objects)
    }

    fn attached_object(
        &self,
        source: &ObjectReference,
    ) -> crate::game::evaluator::RuntimeLookup<ObjectReference> {
        RuntimeQueries::attached_object(&self.query, source)
    }

    fn attached_to_departed(
        &self,
        candidate: &ObjectReference,
        host: &ObjectReference,
    ) -> Option<bool> {
        RuntimeQueries::attached_to_departed(&self.query, candidate, host)
    }

    fn chosen_object(
        &self,
        source: &ObjectReference,
    ) -> crate::game::evaluator::RuntimeLookup<ObjectReference> {
        RuntimeQueries::chosen_object(&self.query, source)
    }

    fn immediate_successor_in_region(
        &self,
        reference: &ObjectReference,
        region: ObjectLocation,
    ) -> crate::game::evaluator::RuntimeLookup<ObjectReference> {
        use crate::game::evaluator::RuntimeLookup;
        let arrival = RuntimeQueries::immediate_successor_in_region(&self.query, reference, region);
        // A payment stage reads arrivals of its own preparation (CR 400.7).
        // An earlier, unrelated move into the same region also has the right
        // predecessor. Its timestamp lies outside the resolving interval.
        if let RuntimeLookup::Present(ObjectReference::Live(id)) = &arrival
            && self
                .query
                .pack
                .catalog()
                .ability(self.ability)
                .is_some_and(|definition| {
                    !definition.resolution_objects.is_empty()
                        && definition
                            .resolution_payment
                            .as_ref()
                            .is_some_and(|payment| payment.preparation_program.is_some())
                })
            && !self
                .query
                .active_flow()
                .stack
                .resolving_since
                .is_some_and(|start| {
                    self.query
                        .object(*id)
                        .is_some_and(|object| object.created_at >= start)
                })
        {
            return RuntimeLookup::Absent;
        }
        arrival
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
        self.query.player_cards_drawn_this_turn(player)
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
    fn spell_snow_mana_spent(&self) -> Option<i64> {
        Some(crate::game::mana_spent::source_payment(self.query, &self.source).snow())
    }
    fn spell_mana_total(&self) -> Option<i64> {
        Some(crate::game::mana_spent::source_payment(self.query, &self.source).total())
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
    fn mode_chooser(&self) -> Option<PlayerId> {
        self.choices.mode_chooser()
    }
    fn spell_used_teamwork(&self) -> Option<bool> {
        Some(self.choices.teamwork_paid.is_paid())
    }
    fn spell_cast_during_own_main_phase(&self) -> Option<bool> {
        Some(self.choices.main_phase_caster() == Some(self.source_controller))
    }
    fn spell_prowl_paid(&self) -> Option<bool> {
        Some(self.choices.prowl == crate::state::ProwlCost::Paid)
    }
    fn spell_cast_test(&self, test: vizier_content_magic::CastTest) -> Option<bool> {
        if test.fact == vizier_content_magic::CastFact::SnowManaOfOwnColorSpent {
            return None;
        }
        // The source of a resolving spell's program is that spell or copy.
        let record = crate::game::cast_record::CastRecord::from_role(
            &self.query.reference_object(&self.source)?.role,
        )?;
        Some(crate::game::cast_record::holds(
            self.query,
            Some(record),
            None,
            self.source_controller,
            test,
        ))
    }
    fn spell_was_kicked(&self) -> Option<bool> {
        Some(self.choices.times_kicked > 0)
    }
    fn remembered_player(&self) -> RuntimeLookup<PlayerId> {
        crate::game::remembered_player::read(self.query, &self.source, self.ability)
    }
    fn ability_resolutions_this_turn(&self) -> Option<i64> {
        Some(crate::game::ability_resolutions::count(
            self.query,
            &self.source,
            self.ability,
        ))
    }
    fn permanent_casting_mana(&self, selector: i64) -> Option<i64> {
        crate::game::casting_mana::read(self.query, &self.source, selector)
    }
    fn spell_times_kicked(&self) -> Option<i64> {
        Some(i64::from(self.choices.times_kicked))
    }
    fn conjure_mark(&self) -> Option<i64> {
        RuntimeQueries::conjure_mark(&self.query)
    }
    fn conjured_since(&self, mark: i64) -> Option<Vec<ObjectReference>> {
        RuntimeQueries::conjured_since(&self.query, mark)
    }
    fn attachable_cards(
        &self,
        cards: &[ObjectReference],
        host: &ObjectReference,
    ) -> Option<Vec<ObjectReference>> {
        RuntimeQueries::attachable_cards(&self.query, cards, host)
    }
    fn stack_copies_of(&self, cards: &[ObjectReference]) -> Option<usize> {
        RuntimeQueries::stack_copies_of(&self.query, cards)
    }
    fn intensity_added(&self, card: &ObjectReference) -> Option<i64> {
        RuntimeQueries::intensity_added(&self.query, card)
    }
    fn departed_target(&self, object: &ObjectReference) -> Option<crate::state::TargetRef> {
        self.settled?;
        self.choices.targets().find_map(|target| {
            let crate::state::TargetRef::Object(chosen) = target else {
                return None;
            };
            let mut departed = ObjectReference::Live(*chosen);
            self.query.resume_information_reference(&mut departed)?;
            (departed == *object).then(|| target.clone())
        })
    }

    fn target_is_legal(&self, target_spec: u32, target: &crate::state::TargetRef) -> bool {
        if let Some(legal) = self.legal_at_start(target_spec, target) {
            return legal;
        }
        self.individually_legal(target_spec, target) && self.group_relations_hold(target_spec)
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

    fn object_counts_as_named(
        &self,
        object: &ObjectReference,
        name: vizier_core::Hash256,
    ) -> Option<bool> {
        RuntimeQueries::object_counts_as_named(&self.query, object, name)
    }

    fn object_has_card_name(
        &self,
        object: &ObjectReference,
        name: vizier_content_magic::CardNameId,
    ) -> Option<bool> {
        RuntimeQueries::object_has_card_name(&self.query, object, name)
    }

    fn object_qualities(
        &self,
        object: &ObjectReference,
        quality: vizier_rules::ObjectQuality,
    ) -> Option<Vec<crate::game::evaluator::QualityValue>> {
        self.query.object_qualities(object, quality)
    }

    fn object_attacks_player(
        &self,
        object: &ObjectReference,
        defender: vizier_rules::AttackedKind,
        player: PlayerId,
    ) -> Option<bool> {
        self.query.object_attacks_player(object, defender, player)
    }

    fn same_object(&self, left: &ObjectReference, right: &ObjectReference) -> bool {
        self.query.same_object(left, right)
    }

    fn object_blocks(&self, blocker: &ObjectReference, attacker: &ObjectReference) -> Option<bool> {
        self.query.object_blocks(blocker, attacker)
    }

    fn object_acted_with(
        &self,
        object: &ObjectReference,
        act: (vizier_rules::PairAct, vizier_rules::PairRole),
        inputs: &[crate::game::evaluator::PredicateInput<'_>],
        test: &mut crate::game::evaluator::PartnerTest<'_>,
    ) -> Option<Result<bool, crate::game::evaluator::EvaluationError>> {
        self.query.object_acted_with(object, act, inputs, test)
    }

    fn object_block_partners(
        &self,
        object: &ObjectReference,
        role: vizier_rules::BlockRole,
    ) -> Option<Vec<ObjectReference>> {
        self.query.object_block_partners(object, role)
    }

    fn object_paired_partner(&self, object: &ObjectReference) -> Option<Option<ObjectReference>> {
        self.query.object_paired_partner(object)
    }
    fn mana_sources(&self, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.query.mana_sources(object)
    }
    fn casting_mana_sources(&self) -> Option<Vec<ObjectReference>> {
        crate::game::spent_mana_sources::of(self.query, &self.source)
    }
    fn activation_mana_color_mask(&self) -> Option<vizier_content_magic::ColorSet> {
        self.query.activation_mana_color_mask()
    }

    fn activation_mana_colors_spent(&self) -> Option<i64> {
        self.query.activation_mana_colors_spent()
    }

    fn activation_mana_sources(&self) -> Option<Vec<ObjectReference>> {
        self.query.activation_mana_sources()
    }

    fn object_attachments(&self, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.query.object_attachments(object)
    }

    fn player_attachments(&self, player: PlayerId) -> Option<Vec<ObjectReference>> {
        self.query.player_attachments(player)
    }

    fn object_has_nonmana_activated_ability(&self, object: &ObjectReference) -> Option<bool> {
        self.query.object_has_nonmana_activated_ability(object)
    }

    fn object_has_keyword_family(
        &self,
        object: &ObjectReference,
        family: vizier_rules::KeywordFamilyFact,
    ) -> Option<bool> {
        self.query.object_has_keyword_family(object, family)
    }

    fn object_shared_values(
        &self,
        object: &ObjectReference,
        quality: vizier_rules::SharedQuality,
    ) -> Option<Vec<crate::game::evaluator::QualityValue>> {
        self.query.object_shared_values(object, quality)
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
        match self.target_object_reference(*object) {
            ObjectReference::Live(_) => RuntimeQueries::target_owner(&self.query, target),
            departed @ ObjectReference::LastKnown(_) => self.query.reference_owner(&departed),
        }
    }

    fn milled_number(&self, player: PlayerId, count: i64) -> Option<i64> {
        RuntimeQueries::milled_number(&self.query, player, count)
    }

    fn scried_number(&self, player: PlayerId, count: i64) -> Option<i64> {
        RuntimeQueries::scried_number(&self.query, player, count)
    }

    fn scry_is_drawn(&self, player: PlayerId) -> Option<bool> {
        RuntimeQueries::scry_is_drawn(&self.query, player)
    }

    fn proliferated_number(&self, player: PlayerId, times: i64) -> Option<i64> {
        RuntimeQueries::proliferated_number(&self.query, player, times)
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

    fn present_objects(&self, set: vizier_rules::PresentSet) -> Option<Vec<ObjectReference>> {
        self.query.present_objects(set)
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

    fn object_has_deck_card_type(
        &self,
        object: &ObjectReference,
        kind: vizier_content_magic::DeckCardType,
    ) -> Option<bool> {
        RuntimeQueries::object_has_deck_card_type(&self.query, object, kind)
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

    fn chosen_quality(
        &self,
        source: &ObjectReference,
        kind: vizier_rules::EntryValueKind,
    ) -> Result<
        Option<crate::game::evaluator::ChosenQuality>,
        crate::game::evaluator::EvaluationError,
    > {
        RuntimeQueries::chosen_quality(&self.query, source, kind)
    }
    fn object_has_subtype_id(
        &self,
        object: &ObjectReference,
        subtype: vizier_content_magic::SubtypeId,
    ) -> Option<bool> {
        RuntimeQueries::object_has_subtype_id(&self.query, object, subtype)
    }
    fn object_has_any_subtype_id(
        &self,
        object: &ObjectReference,
        subtypes: &[vizier_content_magic::SubtypeId],
    ) -> Option<bool> {
        RuntimeQueries::object_has_any_subtype_id(&self.query, object, subtypes)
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

    fn cards_exiled_with(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        RuntimeQueries::cards_exiled_with(&self.query, source)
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

    fn object_may_be_given_up(&self, object: &ObjectReference) -> Option<bool> {
        self.query.object_may_be_given_up(object)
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
    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        RuntimeQueries::players_of_the_game(&self.query)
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

    fn object_excess_damage_this_turn(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_excess_damage_this_turn(&self.query, object)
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

    fn object_command_casts(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_command_casts(&self.query, object)
    }
    fn object_toxic_value(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_toxic_value(&self.query, object)
    }
    fn distinct_mana_costs(&self, objects: &[ObjectReference]) -> Option<i64> {
        RuntimeQueries::distinct_mana_costs(&self.query, objects)
    }
    fn object_mana_value(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_mana_value(&self.query, object)
    }
    fn object_payable_mana_cost(
        &self,
        object: &ObjectReference,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        RuntimeQueries::object_payable_mana_cost(&self.query, object)
    }

    fn object_times_mutated(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_times_mutated(&self.query, object)
    }

    fn emerge_sacrifice_toughness(&self, object: &ObjectReference, otherwise: i64) -> Option<i64> {
        RuntimeQueries::emerge_sacrifice_toughness(&self.query, object, otherwise)
    }

    fn object_toughness(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_toughness(&self.query, object)
    }

    fn object_base_power_toughness(&self, object: &ObjectReference) -> Option<(i64, i64)> {
        RuntimeQueries::object_base_power_toughness(&self.query, object)
    }

    fn object_power(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_power(&self.query, object)
    }

    fn matching_chosen_colors(
        &self,
        source: &ObjectReference,
        object: &ObjectReference,
    ) -> Option<i64> {
        RuntimeQueries::matching_chosen_colors(&self.query, source, object)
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

    fn turn_window_is_open(
        &self,
        player: PlayerId,
        window: vizier_rules::TurnWindow,
    ) -> Option<bool> {
        RuntimeQueries::turn_window_is_open(&self.query, player, window)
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
        next_only: bool,
    ) -> Option<i64> {
        RuntimeQueries::objects_above_source_by_card_type_count(
            &self.query,
            source,
            permanent_types,
            next_only,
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

    fn opponent_count(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::opponent_count(&self.query, player)
    }
    fn player_fact(&self, player: PlayerId, fact: vizier_rules::PlayerFact) -> Option<i64> {
        self.query.player_fact(player, fact)
    }
    fn object_player(
        &self,
        kind: vizier_rules::QueryKind,
        object: &ObjectReference,
    ) -> crate::game::evaluator::RuntimeLookup<PlayerId> {
        self.query.object_player(kind, object)
    }
    fn object_chose_anchor_word(&self, object: &ObjectReference, word: i64) -> Option<bool> {
        self.query.object_chose_anchor_word(object, word)
    }

    fn attacked_recipient(
        &self,
        attacker: &ObjectReference,
    ) -> crate::game::evaluator::RuntimeLookup<crate::state::TargetRef> {
        self.query.attacked_recipient(attacker)
    }
    fn players_relation(
        &self,
        kind: vizier_rules::QueryKind,
        first: PlayerId,
        second: PlayerId,
    ) -> Option<bool> {
        self.query.players_relation(kind, first, second)
    }
    fn moves_this_turn(
        &self,
        moves: vizier_rules::HistoryMoveQuery,
        predicate: Option<&vizier_rules::ObjectPredicate>,
        inputs: &[crate::game::evaluator::PredicateInput<'_>],
        substitutions: &[crate::state::TextWordSubstitution],
    ) -> Option<i64> {
        self.query
            .moves_this_turn(moves, predicate, inputs, substitutions)
    }
    fn player_starting_life(&self, player: PlayerId) -> Option<i64> {
        self.query.player_starting_life(player)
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

    fn player_life_may_become(&self, player: PlayerId, total: i64) -> Option<bool> {
        RuntimeQueries::player_life_may_become(&self.query, player, total)
    }

    fn object_cast_test(
        &self,
        object: &ObjectReference,
        test: vizier_content_magic::CastTest,
    ) -> Option<bool> {
        RuntimeQueries::object_cast_test(&self.query, object, test)
    }

    fn player_controls_snow_swamp(&self, player: PlayerId) -> Option<bool> {
        RuntimeQueries::player_controls_snow_swamp(&self.query, player)
    }

    fn opponents_cards_drawn_this_turn(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::opponents_cards_drawn_this_turn(&self.query, player)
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

    fn players_in_scope(
        &self,
        reference: PlayerId,
        scope: vizier_rules::PlayerScope,
    ) -> Option<Vec<PlayerId>> {
        self.query.players_in_scope(reference, scope)
    }
    fn player_measure(
        &self,
        player: PlayerId,
        measure: vizier_rules::PlayerMeasure,
    ) -> Option<i64> {
        self.query.player_measure(player, measure)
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

    fn object_is_modified(&self, object: &crate::state::ObjectReference) -> Option<bool> {
        self.query.object_is_modified(object)
    }
    fn object_has_state(
        &self,
        object: &crate::state::ObjectReference,
        fact: vizier_rules::ObjectStateFact,
    ) -> Option<bool> {
        self.query.object_has_state(object, fact)
    }
    fn object_counterable(&self, object: &crate::state::ObjectReference) -> Option<bool> {
        // The resolving spell is not one that it counters.
        if *object == self.source {
            return Some(false);
        }
        // Count the same spells the sweep will actually counter.
        if self.query.pack.catalog().ability(self.ability)?.kind
            == vizier_content_magic::AbilityKind::Spell
            && let (ObjectReference::Live(spell), ObjectReference::Live(target)) =
                (&self.source, object)
        {
            return crate::game::stack_sweep::counterable(self.query, *target, Some(*spell)).ok();
        }
        self.query.object_counterable(object)
    }
    fn object_stack_fact(
        &self,
        object: &crate::state::ObjectReference,
        fact: vizier_rules::StackFact,
    ) -> Option<bool> {
        self.query.object_stack_fact(object, fact)
    }
    fn object_ability_source(
        &self,
        object: &crate::state::ObjectReference,
    ) -> Option<Option<crate::state::ObjectReference>> {
        self.query.object_ability_source(object)
    }
    fn object_stack_targets(
        &self,
        object: &crate::state::ObjectReference,
    ) -> Option<crate::game::evaluator::StackTargets> {
        self.query.object_stack_targets(object)
    }
    fn object_was_damaged_by(
        &self,
        object: &crate::state::ObjectReference,
        source: &crate::state::ObjectReference,
    ) -> Option<bool> {
        self.query.object_was_damaged_by(object, source)
    }
    fn object_convoked(
        &self,
        object: &crate::state::ObjectReference,
        source: &crate::state::ObjectReference,
    ) -> Option<bool> {
        self.query.object_convoked(object, source)
    }
    fn object_counters_put(
        &self,
        object: &crate::state::ObjectReference,
        by: Option<vizier_core::PlayerId>,
        kind: Option<vizier_content_magic::CounterKind>,
    ) -> Option<bool> {
        self.query.object_counters_put(object, by, kind)
    }
    fn object_damaged_player(
        &self,
        object: &crate::state::ObjectReference,
        player: vizier_core::PlayerId,
    ) -> Option<bool> {
        self.query.object_damaged_player(object, player)
    }
    fn object_cast_origin(
        &self,
        object: &crate::state::ObjectReference,
    ) -> Option<Option<crate::game::evaluator::CastOriginRead>> {
        self.query.object_cast_origin(object)
    }
    fn object_reference_has_counter(&self, object: &crate::state::ObjectReference) -> Option<bool> {
        self.query.object_reference_has_counter(object)
    }
    fn object_reference_counter_count(
        &self,
        object: &crate::state::ObjectReference,
        counter_kind: i64,
    ) -> Option<i64> {
        self.query
            .object_reference_counter_count(object, counter_kind)
    }
    fn creator_counter_count(
        &self,
        token: &crate::state::ObjectReference,
        counter_kind: i64,
    ) -> Option<i64> {
        self.query.creator_counter_count(token, counter_kind)
    }
    fn object_counter_kind_count(&self, object: vizier_core::ObjectId) -> Option<usize> {
        self.query.object_counter_kind_count(object)
    }
    fn player_counter_kind_count(&self, player: PlayerId) -> Option<usize> {
        RuntimeQueries::player_counter_kind_count(&self.query, player)
    }

    fn spell_object_targets(&self, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        RuntimeQueries::spell_object_targets(&self.query, object)
    }
    fn spell_announced_x(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::spell_announced_x(&self.query, object)
    }
    fn object_times_kicked(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_times_kicked(&self.query, object)
    }

    fn damage_until_lethal(
        &self,
        target: &crate::state::TargetRef,
        source: &ObjectReference,
    ) -> Option<i64> {
        RuntimeQueries::damage_until_lethal(&self.query, target, source)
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
    fn player_spells_cast_this_turn(
        &self,
        player: PlayerId,
        qualifier: Option<vizier_content_magic::SpellCastQualifier>,
    ) -> Option<i64> {
        self.query.player_spells_cast_this_turn(player, qualifier)
    }
    fn player_graveyard_card_type_count(&self, player: PlayerId) -> Option<i64> {
        self.query.player_graveyard_card_type_count(player)
    }
    fn player_party_size(&self, player: PlayerId) -> Option<i64> {
        self.query.player_party_size(player)
    }
    fn player_life_gained_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.query.player_life_gained_this_turn(player)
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

    fn filtered_creature_deaths_this_turn(
        &self,
        player: vizier_core::PlayerId,
        filter: vizier_rules::CreatureDeathFilter,
    ) -> Option<i64> {
        self.query
            .filtered_creature_deaths_this_turn(player, filter)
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
    /// An ability that resolves with illegal targets is never removed.
    pub(in crate::game) fn all_selected_targets_illegal(&self) -> bool {
        if self
            .query
            .pack
            .catalog()
            .ability(self.ability)
            .is_some_and(|ability| {
                ability
                    .traits
                    .contains(&vizier_content_magic::AbilityTrait::ResolvesWithIllegalTargets)
            })
        {
            return false;
        }
        if self.settled.is_some() {
            let mut targets = self.choices.target_groups.iter().flat_map(|group| {
                let spec = group.restriction.0;
                group.targets.iter().map(move |target| (spec, target))
            });
            return self.choices.targets().next().is_some()
                && targets.all(|(spec, target)| self.legal_at_start(spec, target) == Some(false));
        }
        // Each group reads what its targets hold together once.
        let mut selected = false;
        for group in &self.choices.target_groups {
            let spec = group.restriction.0;
            let holds = self.group_relations_hold(spec);
            for target in &group.targets {
                selected = true;
                if holds && self.individually_legal(spec, target) {
                    return false;
                }
            }
        }
        selected
    }

    /// The answer of the start of the resolution for a chosen target. Only a
    /// target of a declared group has one.
    fn legal_at_start(&self, target_spec: u32, target: &crate::state::TargetRef) -> Option<bool> {
        let settled = self.settled?;
        if target_spec == vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC
            || target_spec == vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC
        {
            return None;
        }
        let (occurrence, group) = self
            .choices
            .target_groups
            .iter()
            .enumerate()
            .find(|(_, group)| group.restriction.0 == target_spec)?;
        let index = group.targets.iter().position(|chosen| chosen == target)?;
        Some(!settled.was_illegal(target_spec, occurrence, index))
    }

    /// Whether the target satisfies the condition of each target of `spec`.
    fn individually_legal(&self, target_spec: u32, target: &crate::state::TargetRef) -> bool {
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
                    && self.of_chosen_player(group, target)
                    && self.shares_chosen_type(group, target)
                    && self.attached_to_chosen(group, target)
                    && self.at_most_chosen(group, target)
                    && self.keeps_a_class(group, target)
                    && self.of_target_chooser(group, target)
                    && crate::game::opponent_target_groups::legal(self.query, target_spec, target)
            })
    }

    /// "An opponent chooses target creature they control": the permanent
    /// stays one of the player who chose it (rule 608.2b).
    fn of_target_chooser(
        &self,
        definition: &TargetGroupDefinition,
        target: &crate::state::TargetRef,
    ) -> bool {
        let (crate::state::TargetRef::Object(object), Some(chooser)) =
            (target, self.choices.target_chooser())
        else {
            return true;
        };
        !stays_with_its_chooser(definition) || self.query.controller(*object) == Some(chooser)
    }

    /// "One target card of each color", read for one target (rule 608.2b). A
    /// target that has no class left is illegal by itself, and the others
    /// keep theirs.
    fn keeps_a_class(
        &self,
        definition: &TargetGroupDefinition,
        target: &crate::state::TargetRef,
    ) -> bool {
        use vizier_content_magic::TargetRelation as Relation;
        let crate::state::TargetRef::Object(object) = target else {
            return true;
        };
        relations::stated(&definition.predicate).all(|relation| {
            !matches!(
                relation,
                Relation::OneOfEachColor | Relation::OneOfEachCardType
            ) || self
                .query
                .target_relation(relation, &[Target::Object(*object)], |_| None)
                .members
                .iter()
                .all(|(_, values)| !values.is_empty())
        })
    }

    /// "That player controls", read for one target (rule 608.2b). A chosen
    /// permanent that left names no player here, and then the target keeps
    /// the answer of the announcement.
    fn of_chosen_player(
        &self,
        definition: &TargetGroupDefinition,
        target: &crate::state::TargetRef,
    ) -> bool {
        relations::stated(&definition.predicate).all(|relation| {
            let vizier_content_magic::TargetRelation::ControlledByTargetPlayer { target_group } =
                relation
            else {
                return true;
            };
            let controller = |target: &crate::state::TargetRef| match target {
                crate::state::TargetRef::Player(player) => Some(*player),
                crate::state::TargetRef::Object(object) => {
                    self.query.target_seat(crate::game::Target::Object(*object))
                }
                crate::state::TargetRef::Team(_) => None,
            };
            let named = self
                .choices
                .target_groups
                .iter()
                .filter(|group| group.restriction.0 == u32::from(*target_group))
                .flat_map(|group| &group.targets)
                .find_map(controller);
            named.is_none_or(|named| controller(target) == Some(named))
        })
    }

    /// "Attached to that creature", read for one target (rule 608.2b). An
    /// illegal creature has nothing attached to it for this ability.
    fn attached_to_chosen(
        &self,
        definition: &TargetGroupDefinition,
        target: &crate::state::TargetRef,
    ) -> bool {
        relations::stated(&definition.predicate).all(|relation| {
            let vizier_content_magic::TargetRelation::AttachedToTargets { target_group } = relation
            else {
                return true;
            };
            let crate::state::TargetRef::Object(object) = target else {
                return false;
            };
            let Some(host) = self.query.attached_object(*object) else {
                return false;
            };
            self.choices
                .target_groups
                .iter()
                .filter(|group| group.restriction.0 == u32::from(*target_group))
                .flat_map(|group| &group.targets)
                .any(|named| {
                    *named == crate::state::TargetRef::Object(host)
                        && self.individually_legal(u32::from(*target_group), named)
                })
        })
    }

    /// "Shares a card type with it", read for one target with the types of
    /// this moment (rule 608.2b). A chosen permanent that left has no type to
    /// compare, and then the target keeps the answer of the announcement.
    fn shares_chosen_type(
        &self,
        definition: &TargetGroupDefinition,
        target: &crate::state::TargetRef,
    ) -> bool {
        relations::stated(&definition.predicate).all(|relation| {
            let vizier_content_magic::TargetRelation::SharesTypeWithTargets {
                target_group,
                permanent,
                listed,
            } = relation
            else {
                return true;
            };
            let types = |target: &crate::state::TargetRef| {
                let crate::state::TargetRef::Object(object) = target else {
                    return Vec::new();
                };
                self.query.shared_types(
                    &crate::state::ObjectReference::Live(*object),
                    (*permanent, *listed),
                )
            };
            let named = self
                .choices
                .target_groups
                .iter()
                .filter(|group| group.restriction.0 == u32::from(*target_group))
                .flat_map(|group| &group.targets)
                .map(types)
                .find(|held| !held.is_empty());
            named.is_none_or(|named| types(target).iter().any(|held| named.contains(held)))
        })
    }

    /// "With equal or lesser mana value", read for one target with the
    /// numbers of this moment (rule 608.2b). A chosen permanent that left has
    /// no number to compare, and then the target keeps the answer of the
    /// announcement.
    fn at_most_chosen(
        &self,
        definition: &TargetGroupDefinition,
        target: &crate::state::TargetRef,
    ) -> bool {
        relations::stated(&definition.predicate).all(|relation| {
            let vizier_content_magic::TargetRelation::AtMostTargets {
                target_group,
                number,
            } = relation
            else {
                return true;
            };
            let value = |target: &crate::state::TargetRef| {
                let crate::state::TargetRef::Object(object) = target else {
                    return None;
                };
                self.query
                    .target_number(&crate::state::ObjectReference::Live(*object), *number)
            };
            let bound = self
                .choices
                .target_groups
                .iter()
                .filter(|group| group.restriction.0 == u32::from(*target_group))
                .flat_map(|group| &group.targets)
                .find_map(value);
            bound.is_none_or(|bound| value(target).is_some_and(|value| value <= bound))
        })
    }

    /// CR 608.2b: whether the targets of a group that are still legal hold
    /// what the group states about them together. When they do not, none of
    /// them is a legal target.
    fn group_relations_hold(&self, target_spec: u32) -> bool {
        let Some(definition) =
            vizier_content_magic::opponent_target_groups::definition(self.groups, target_spec)
        else {
            return true;
        };
        let shared = relations::shared_player(&definition.predicate);
        // A count is no relation that the targets can lose.
        let mut stated = relations::stated(&definition.predicate)
            .filter(|relation| {
                // Each target holds these by itself (`individually_legal`).
                !matches!(
                    relation,
                    vizier_content_magic::TargetRelation::ExactCount(_)
                        | vizier_content_magic::TargetRelation::AdditionalPerKick
                        | vizier_content_magic::TargetRelation::ControlledByTargetPlayer { .. }
                        | vizier_content_magic::TargetRelation::SharesTypeWithTargets { .. }
                        | vizier_content_magic::TargetRelation::AttachedToTargets { .. }
                        | vizier_content_magic::TargetRelation::AtMostTargets { .. }
                )
            })
            .peekable();
        if shared.is_none() && stated.peek().is_none() {
            return true;
        }
        let chosen = self
            .choices
            .target_groups
            .iter()
            .filter(|group| group.restriction.0 == target_spec)
            .flat_map(|group| &group.targets)
            .filter(|target| self.individually_legal(target_spec, target))
            .filter_map(|target| match target {
                crate::state::TargetRef::Player(player) => Some(Target::Player(*player)),
                crate::state::TargetRef::Object(object) => Some(Target::Object(*object)),
                crate::state::TargetRef::Team(_) => None,
            })
            .collect::<Vec<_>>();
        shared.is_none_or(|shared| {
            self.query
                .shared_player_relation(shared, &chosen)
                .holds(&chosen)
        }) && stated.all(|relation| {
            self.query
                .target_relation(relation, &chosen, |input| self.relation_limit(input))
                .holds(&chosen)
        })
    }

    fn relation_limit(&self, input: &vizier_content_magic::TargetPredicateInput) -> Option<i64> {
        use vizier_content_magic::TargetPredicateInput as Input;
        match input {
            Input::ChosenX => self
                .variables
                .and_then(|variables| variables.get(&crate::state::VariableId(0)))
                .map(|value| value.get().max(0)),
            Input::Counted { program, register } => super::super::condition_program::count(
                self.query,
                *program,
                *register,
                &self.source,
                self.source_controller,
            )
            .ok(),
            Input::EventAmount => self.observation.event_amount(),
            Input::Source
            | Input::SourceSuccessor
            | Input::EventSuccessor
            | Input::Controller
            | Input::EventPlayer
            | Input::DefendingPlayer
            | Input::ActivePlayer
            | Input::EventObject(_)
            | Input::ControllerGraveyardSize
            | Input::SourceTimesKicked
            | Input::ScaledX { .. }
            | Input::Subtype(_) => None,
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
        // The printed test was made as the target was chosen. A chosen
        // player only has to be an opponent still (rule 608.2b).
        let as_announced = relations::stated(&definition.predicate).any(|relation| {
            matches!(
                relation,
                vizier_content_magic::TargetRelation::AtAnnouncement
            )
        });
        let predicate = if as_announced {
            &TargetPredicate::OpponentPlayer
        } else {
            &definition.predicate
        };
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
            predicate,
            self.source_controller,
            &self.source,
            self.variables,
            target,
            TargetingContext {
                // Rule 608.2b. A rule that keeps spells or abilities from
                // targeting is asked again as this one resolves.
                ability_kind: self
                    .query
                    .pack
                    .catalog()
                    .ability(self.ability)
                    .map(|ability| ability.kind),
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
    type Context = (u32, &'a TargetGroupDefinition, bool);
    type Error = ();
    fn bind(
        &self,
        group: &vizier_engine::target_filter::GroupRef<'_, crate::state::TargetRef>,
    ) -> Result<Self::Context, ()> {
        let id = group.restriction.0;
        vizier_content_magic::opponent_target_groups::definition(self.groups, id)
            .map(|definition| (id, definition, self.group_relations_hold(id)))
            .ok_or(())
    }
    fn legal(
        &self,
        definition: &Self::Context,
        target: &crate::state::TargetRef,
    ) -> Result<bool, ()> {
        // A later instruction reads the answer of the start (rule 608.2b).
        if let Some(legal) = self.legal_at_start(definition.0, target) {
            return Ok(legal);
        }
        Ok(definition.2
            && self.target_matches(definition.1, target)
            && self.keeps_a_class(definition.1, target)
            && crate::game::opponent_target_groups::legal(self.query, definition.0, target))
    }
}

/// Whether the group says "they control" about the player who chooses it.
pub(in crate::game) fn stays_with_its_chooser(definition: &TargetGroupDefinition) -> bool {
    definition.chooser == vizier_content_magic::TargetChooser::OpponentChosenByAbilityController
        && matches!(
            definition.predicate,
            vizier_content_magic::TargetPredicate::PermanentCharacteristics {
                controller:
                    vizier_content_magic::TargetControllerRelation::OpponentOfSourceController,
                ..
            }
        )
}
