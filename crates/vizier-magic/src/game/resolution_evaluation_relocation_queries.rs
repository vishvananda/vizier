//! Read only the exact public target of a completed return or destruction.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::evaluator::RuntimeQueries;
use crate::game::query::{AbilityTargetQueries, RulesQuery};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    ObjectLocation, ObjectReference, ObjectRole, TargetRef, VisibilityScope, ZoneKind,
};
use vizier_content_magic::{
    BasicLandType, CardTypeId, NumberExpr, TargetComparison, TargetControllerRelation,
    TargetNumericComparison, TargetNumericValue, TargetObjectRole, TargetOwnerRelation,
    TargetPredicate,
};
use vizier_core::PlayerId;
use vizier_rules::RegionKind;

pub(super) struct Queries<'a> {
    query: RulesQuery<'a>,
    target: TargetRef,
    owner: PlayerId,
    spec: u32,
}

impl<'a> Queries<'a> {
    pub(super) fn new(
        engine: &'a MagicEngine,
        inputs: &AbilityTargetQueries<'_>,
        destruction: bool,
    ) -> Result<Self, EngineFault> {
        let [selected] = inputs.choices.target_groups.as_slice() else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let [target @ TargetRef::Object(object)] = selected.targets.as_slice() else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let [definition] = inputs.groups else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let land = engine.pack.catalog().registries.card_types.id_for("Land");
        let creature = engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for("Creature");
        let power_bound =
            if let TargetPredicate::ObjectNumericComparison(TargetNumericComparison {
                role: TargetObjectRole::Permanent,
                required_types,
                value: TargetNumericValue::Power,
                comparison: TargetComparison::GreaterThanOrEqual,
                operand: NumberExpr::Constant(bound),
            }) = &definition.predicate
            {
                creature
                    .filter(|kind| required_types == &[*kind])
                    .map(|_| *bound)
            } else {
                node_creature_power_bound(&definition.predicate)
            };
        let creature_only = power_bound.is_some()
            || creature.is_some_and(|kind| {
                definition.predicate == TargetPredicate::PermanentTypes(vec![kind])
            });
        if selected.restriction.0 != 1
            || (destruction
                && !(creature_only
                    || definition.predicate == TargetPredicate::CreatureOrPlaneswalker))
            || (!destruction
                && land.is_none_or(|kind| definition.predicate != nonland_predicate(kind)))
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let query = engine.rules_query();
        // Indestructibility, regeneration and replacements can keep the target
        // in place. Current legality is sufficient only for that exact object.
        if destruction && query.object(*object).is_some() {
            if !inputs.target_is_legal(selected.restriction.0, target) {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            return Ok(Self {
                query,
                target: target.clone(),
                owner: query
                    .owner(*object)
                    .ok_or(EngineFault::InvalidInFlightCursor)?,
                spec: selected.restriction.0,
            });
        }
        let mut reference = ObjectReference::Live(*object);
        query
            .resume_information_reference(&mut reference)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let ObjectReference::LastKnown(id) = reference else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        let snapshot = query
            .last_known(id)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        if snapshot.visibility != VisibilityScope::Public
            || snapshot.object.id != *object
            || power_bound.is_some_and(|bound| {
                snapshot
                    .characteristics
                    .power
                    .is_none_or(|power| power.get() < bound)
            })
            || snapshot.object.location != engine.location(ZoneKind::Battlefield, None)
            || !matches!(snapshot.object.role, ObjectRole::Permanent(_))
            || if destruction {
                !if creature_only {
                    &["Creature"][..]
                } else {
                    &["Creature", "Planeswalker"][..]
                }
                .iter()
                .filter_map(|name| engine.pack.catalog().registries.card_types.id_for(name))
                .any(|kind| {
                    snapshot
                        .characteristics
                        .type_line
                        .card_types
                        .contains(&kind)
                })
            } else {
                land.is_some_and(|kind| {
                    snapshot
                        .characteristics
                        .type_line
                        .card_types
                        .contains(&kind)
                })
            }
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        Ok(Self {
            query,
            target: target.clone(),
            owner: snapshot.effective_owner,
            spec: selected.restriction.0,
        })
    }

    pub(super) fn matches_return(&self, target: &TargetRef) -> bool {
        *target == self.target
    }

    pub(super) fn destination(&self) -> ObjectLocation {
        self.query.location(ZoneKind::Hand, Some(self.owner))
    }
}

/// Recognize the node compiler's input-free creature power predicate. The
/// retained public target must satisfy both atoms at departure (rule 608.2b).
fn node_creature_power_bound(predicate: &TargetPredicate) -> Option<i64> {
    use vizier_content_magic::{PermanentType, TargetObjectDomain};
    use vizier_rules::{IntegerComparison, ObjectNumber, ObjectPredicate};
    let TargetPredicate::ObjectMatching {
        domain: TargetObjectDomain::Permanent,
        predicate: ObjectPredicate::All(atoms),
        inputs,
    } = predicate
    else {
        return None;
    };
    if !inputs.is_empty() {
        return None;
    }
    let ([
        ObjectPredicate::CardTypes(types),
        ObjectPredicate::Compare {
            number: ObjectNumber::Power,
            comparison: IntegerComparison::GreaterThanOrEqual,
            value,
        },
    ]
    | [
        ObjectPredicate::Compare {
            number: ObjectNumber::Power,
            comparison: IntegerComparison::GreaterThanOrEqual,
            value,
        },
        ObjectPredicate::CardTypes(types),
    ]) = atoms.as_slice()
    else {
        return None;
    };
    (*types == PermanentType::Creature.runtime_bit()).then_some(*value)
}

fn nonland_predicate(land: CardTypeId) -> TargetPredicate {
    TargetPredicate::PermanentCharacteristics {
        required_types: Vec::new(),
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: vec![land],
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: TargetControllerRelation::Any,
        owner: TargetOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}

impl RuntimeQueries for Queries<'_> {
    fn same_object(&self, left: &ObjectReference, right: &ObjectReference) -> bool {
        self.query.same_object(left, right)
    }

    fn cards_exiled_with(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.query.cards_exiled_with(source)
    }
    fn controlled_basic_land_count(
        &self,
        player: PlayerId,
        land_type: BasicLandType,
    ) -> Option<i64> {
        self.query.controlled_basic_land_count(player, land_type)
    }
    fn target_is_legal(&self, target_spec: u32, target: &TargetRef) -> bool {
        target_spec == self.spec && *target == self.target
    }
    fn target_owner(&self, target: &TargetRef) -> Option<PlayerId> {
        (*target == self.target).then_some(self.owner)
    }
    fn region(&self, kind: RegionKind, owner: Option<PlayerId>) -> Option<ObjectLocation> {
        self.query.region(kind, owner)
    }
    fn object_controller(&self, object: &ObjectReference) -> Option<PlayerId> {
        self.query.object_controller(object)
    }
    fn object_owner(&self, object: &ObjectReference) -> Option<PlayerId> {
        self.query.object_owner(object)
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        self.query.players_in_turn_order()
    }
    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        self.query.players_of_the_game()
    }
    fn object_mana_value(&self, object: &ObjectReference) -> Option<i64> {
        self.query.object_mana_value(object)
    }
    fn object_payable_mana_cost(
        &self,
        object: &ObjectReference,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        self.query.object_payable_mana_cost(object)
    }
    fn object_times_mutated(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_times_mutated(&self.query, object)
    }

    fn emerge_sacrifice_toughness(&self, object: &ObjectReference, otherwise: i64) -> Option<i64> {
        RuntimeQueries::emerge_sacrifice_toughness(&self.query, object, otherwise)
    }

    fn object_toughness(&self, object: &ObjectReference) -> Option<i64> {
        self.query.object_toughness(object)
    }
    fn object_base_power_toughness(&self, object: &ObjectReference) -> Option<(i64, i64)> {
        self.query.object_base_power_toughness(object)
    }
    fn matching_chosen_colors(
        &self,
        source: &ObjectReference,
        object: &ObjectReference,
    ) -> Option<i64> {
        self.query.matching_chosen_colors(source, object)
    }

    fn object_chosen_color(&self, object: &ObjectReference) -> Option<i64> {
        self.query.object_chosen_color(object)
    }

    fn object_chosen_basic_land_type(&self, object: &ObjectReference) -> Option<i64> {
        self.query.object_chosen_basic_land_type(object)
    }
    fn object_characteristic_count(&self, object: &ObjectReference, selector: i64) -> Option<i64> {
        self.query.object_characteristic_count(object, selector)
    }
    fn opponent_count(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::opponent_count(&self.query, player)
    }
    fn player_fact(&self, player: PlayerId, fact: vizier_rules::PlayerFact) -> Option<i64> {
        self.query.player_fact(player, fact)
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
        self.query.player_life_total(player)
    }
    fn opponents_cards_drawn_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.query.opponents_cards_drawn_this_turn(player)
    }

    fn opponents_damage_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.query.opponents_damage_this_turn(player)
    }

    fn player_damage_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.query.player_damage_this_turn(player)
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
    fn spell_object_targets(&self, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.query.spell_object_targets(object)
    }
    fn spell_announced_x(&self, object: &ObjectReference) -> Option<i64> {
        self.query.spell_announced_x(object)
    }
    fn object_times_kicked(&self, object: &ObjectReference) -> Option<i64> {
        self.query.object_times_kicked(object)
    }
    fn damage_until_lethal(&self, target: &TargetRef, source: &ObjectReference) -> Option<i64> {
        self.query.damage_until_lethal(target, source)
    }
    fn object_counter_count(&self, target: &TargetRef, counter_kind: i64) -> Option<i64> {
        self.query.object_counter_count(target, counter_kind)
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
    fn player_party_size(&self, player: PlayerId) -> Option<i64> {
        self.query.player_party_size(player)
    }
    fn player_life_gained_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.query.player_life_gained_this_turn(player)
    }
    fn player_permanent_left_battlefield_this_turn(&self, player: PlayerId) -> Option<bool> {
        self.query
            .player_permanent_left_battlefield_this_turn(player)
    }
    fn void_condition(&self) -> Option<bool> {
        self.query.void_condition()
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
        self.query.creatures_died_this_turn()
    }
    fn target_controller(&self, target: &TargetRef) -> Option<PlayerId> {
        self.query.target_controller(target)
    }
    fn target_power(&self, target: &TargetRef) -> Option<i64> {
        self.query.target_power(target)
    }
}

#[cfg(test)]
mod node_target_tests {
    use super::node_creature_power_bound;
    use vizier_content_magic::{
        PermanentType, TargetObjectDomain, TargetPredicate, TargetPredicateInput,
    };
    use vizier_rules::{IntegerComparison, ObjectNumber, ObjectPredicate};

    #[test]
    fn recognizes_only_the_input_free_creature_power_bound() {
        let creature = ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit());
        let power = ObjectPredicate::Compare {
            number: ObjectNumber::Power,
            comparison: IntegerComparison::GreaterThanOrEqual,
            value: 4,
        };
        let predicate = |atoms, domain, inputs| TargetPredicate::ObjectMatching {
            domain,
            predicate: ObjectPredicate::All(atoms),
            inputs,
        };
        assert_eq!(
            node_creature_power_bound(&predicate(
                vec![creature.clone(), power.clone()],
                TargetObjectDomain::Permanent,
                vec![]
            )),
            Some(4)
        );
        assert_eq!(
            node_creature_power_bound(&predicate(
                vec![power.clone(), creature.clone()],
                TargetObjectDomain::Permanent,
                vec![]
            )),
            Some(4)
        );
        for denied in [
            predicate(
                vec![creature.clone(), power.clone(), ObjectPredicate::Token],
                TargetObjectDomain::Permanent,
                vec![],
            ),
            predicate(
                vec![creature.clone(), power.clone()],
                TargetObjectDomain::Graveyard,
                vec![],
            ),
            predicate(
                vec![creature.clone(), power.clone()],
                TargetObjectDomain::Permanent,
                vec![TargetPredicateInput::Controller],
            ),
            predicate(
                vec![
                    ObjectPredicate::CardTypes(PermanentType::Artifact.runtime_bit()),
                    power,
                ],
                TargetObjectDomain::Permanent,
                vec![],
            ),
            predicate(
                vec![
                    creature,
                    ObjectPredicate::Compare {
                        number: ObjectNumber::Power,
                        comparison: IntegerComparison::LessThan,
                        value: 4,
                    },
                ],
                TargetObjectDomain::Permanent,
                vec![],
            ),
        ] {
            assert_eq!(node_creature_power_bound(&denied), None);
        }
    }
}
