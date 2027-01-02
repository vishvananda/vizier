//! Bounded typed selection over runtime game objects and players.

use std::collections::BTreeSet;

use vizier_content_magic::{ManaColor, RegionCardType};
use vizier_rules::{
    IntegerComparison, MAXIMUM_BOUNDED_ITEMS, ObjectRelationKind, RegionKind, Register,
    SelectorKind, ValueType,
};

use super::{
    EvaluationError, RegisterFile, RuntimeLookup, RuntimeQueries, RuntimeValue, ability_value,
    basic_land_types, granted_keyword, int_value, object_set_value, player_set_value, player_value,
    region_value, target_set_value,
};
use crate::state::{ObjectReference, TargetRef};

#[path = "evaluator_selection_attachment_hosts.rs"]
mod attachment_hosts;
#[path = "evaluator_selection_card_names.rs"]
pub mod card_names;
#[path = "evaluator_selection_library_tops.rs"]
mod library_tops;
#[path = "evaluator_selection_mana_value.rs"]
mod mana_value;

/// The choice of a selector that offers the same values in every state.
fn fixed_options(
    selector: SelectorKind,
    inputs: &[Register],
) -> Option<vizier_rules::ScalarChoiceKind> {
    use vizier_rules::ScalarChoiceKind;
    Some(match (selector, inputs) {
        (SelectorKind::CardNameOptions, []) => ScalarChoiceKind::CardName,
        // The one excluded creature type that a choice prints.
        (SelectorKind::CreatureTypeOptions, [_except_wall]) => {
            ScalarChoiceKind::CreatureTypeExceptWall
        }
        (SelectorKind::PlayerChoiceOptions, []) => ScalarChoiceKind::Player,
        (SelectorKind::PlayerChoiceOptions, [chooser])
            if chooser.value_type == ValueType::Player =>
        {
            ScalarChoiceKind::OtherPlayer
        }
        (SelectorKind::OpponentChoiceOptions, []) => ScalarChoiceKind::Opponent,
        (SelectorKind::EnergyAmountOptions, []) => ScalarChoiceKind::EnergyAmount,
        (SelectorKind::LifeAmountOptions, []) => ScalarChoiceKind::LifeAmount,
        (SelectorKind::ColorOptions, []) => ScalarChoiceKind::Color,
        (SelectorKind::CreatureTypeOptions, []) => ScalarChoiceKind::CreatureType,
        (SelectorKind::BasicLandTypeOptions, []) => ScalarChoiceKind::BasicLandType,
        (SelectorKind::LandTypeOptions, []) => ScalarChoiceKind::LandType,
        // The two answers are possible independently of the hidden fact.
        (SelectorKind::HandNameGuessOptions, [_, _])
        | (SelectorKind::ManaValueGuessOptions, [_, _, _])
        | (SelectorKind::BooleanOptions, []) => ScalarChoiceKind::Boolean,
        _ => return None,
    })
}

/// One entry for each mana that a source paid.
fn spent_mana_sources(
    sources: Option<Vec<ObjectReference>>,
    maximum: u16,
) -> Result<RuntimeValue, EvaluationError> {
    let sources = sources.ok_or(EvaluationError::UnavailableSelectorQuery(
        SelectorKind::SpentManaSources,
    ))?;
    Ok(RuntimeValue::ObjectSet(bounded(sources, maximum)?))
}

/// A number that a scalar choice can offer.
fn offered_number(
    registers: &RegisterFile,
    register: Register,
    maximum: u16,
) -> Result<u8, EvaluationError> {
    u8::try_from(super::int_value(registers, register.index)?)
        .ok()
        .filter(|number| *number <= vizier_rules::NUMBER_RANGE_MAX)
        .ok_or(EvaluationError::InvalidActionCount(i64::from(maximum)))
}

/// Every number from the first to the second.
fn number_range(
    registers: &RegisterFile,
    (min, max): (Register, Register),
    maximum: u16,
) -> Result<RuntimeValue, EvaluationError> {
    let min = offered_number(registers, min, maximum)?;
    let max = offered_number(registers, max, maximum)?;
    (min <= max)
        .then_some(RuntimeValue::DecisionOptions(
            vizier_rules::ScalarChoiceKind::NumberRange { min, max },
        ))
        .ok_or(EvaluationError::InvalidActionCount(i64::from(maximum)))
}

/// One of two numbers (rule 706.5).
fn number_pair(
    registers: &RegisterFile,
    (first, second): (Register, Register),
    maximum: u16,
) -> Result<RuntimeValue, EvaluationError> {
    Ok(RuntimeValue::DecisionOptions(
        vizier_rules::ScalarChoiceKind::NumberPair {
            first: offered_number(registers, first, maximum)?,
            second: offered_number(registers, second, maximum)?,
        },
    ))
}

fn restricted_names(
    registers: &RegisterFile,
    restriction: Register,
    maximum: u16,
) -> Result<RuntimeValue, EvaluationError> {
    u8::try_from(super::int_value(registers, restriction.index)?)
        .ok()
        .and_then(|index| vizier_content_magic::NameRestriction::ALL.get(usize::from(index)))
        .filter(|restriction| **restriction != vizier_content_magic::NameRestriction::Any)
        .map(|restriction| {
            RuntimeValue::DecisionOptions(vizier_rules::ScalarChoiceKind::CardNameWithin(
                *restriction,
            ))
        })
        .ok_or(EvaluationError::InvalidActionCount(i64::from(maximum)))
}

fn colors_except(
    registers: &RegisterFile,
    excluded: Register,
) -> Result<RuntimeValue, EvaluationError> {
    let RuntimeValue::Color(chosen) = super::require(registers, excluded.index, ValueType::Color)?
    else {
        return Err(EvaluationError::UnsupportedOperation("Select"));
    };
    let mask = crate::state::Color::ALL
        .iter()
        .enumerate()
        .filter(|(_, color)| *color != chosen)
        .fold(0_u8, |mask, (place, _)| mask | 1 << place);
    Ok(RuntimeValue::DecisionOptions(
        vizier_rules::ScalarChoiceKind::ColorSubset(mask),
    ))
}

pub fn evaluate(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    inputs: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    if matches!(
        selector,
        SelectorKind::TopLibraryCardsOfPlayers
            | SelectorKind::ObjectsInRegion
            | SelectorKind::ObjectsInGraveyardsOfPlayers
            | SelectorKind::ObjectsInHandsOfPlayers
            | SelectorKind::ObjectsInSetInRegion
            | SelectorKind::ObjectsInSetCanMoveToRegion
            | SelectorKind::PresentObjects
            | SelectorKind::SourcesOfAbilities
            | SelectorKind::ObjectsInSetInGraveyards
            | SelectorKind::TopObjectsInRegion
            | SelectorKind::BottomObjectsInRegion
            | SelectorKind::TopObjectsOfSetInRegion
            | SelectorKind::TopObjectsThroughMatch
            | SelectorKind::TopObjectsThroughManaValue
            | SelectorKind::ObjectsInRegionByCardType
            | SelectorKind::ObjectsInRegionWithoutCardType
            | SelectorKind::ObjectsInRegionByBasicLandType
            | SelectorKind::ObjectsInRegionByCardTypeWithoutColor
    ) {
        return evaluate_region_selection(queries, selector, inputs, maximum, registers);
    }
    if matches!(
        selector,
        SelectorKind::ObjectsInSetWithLeastPower
            | SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal
            | SelectorKind::RelatedObjectsOfObject
            | SelectorKind::ObjectsInSetWithSubtype
            | SelectorKind::ObjectsInSetWithoutSubtype
            | SelectorKind::ObjectsInSetWithAnySubtype
    ) {
        return evaluate_tail_selection(queries, selector, inputs, maximum, registers);
    }
    if selector == SelectorKind::PlaneCardsInSet {
        return evaluate_plane_cards(queries, inputs, maximum, registers);
    }
    if let (SelectorKind::ObjectsInSetTargetOrSharedColor, [objects, target]) = (selector, inputs) {
        return super::evaluator_radiance::select(queries, *objects, *target, maximum, registers);
    }
    if let (SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject, [objects, aura]) =
        (selector, inputs)
    {
        return evaluate_objects_sharing_attached_creature_type(
            queries, selector, *objects, *aura, maximum, registers,
        );
    }

    if let (SelectorKind::ObjectsInSetEnchantableByObject, [objects, aura]) = (selector, inputs) {
        return evaluate_enchantable_objects(queries, *objects, *aura, maximum, registers);
    }
    if let (SelectorKind::ObjectsInSetAbleToHost, [hosts, attachments]) = (selector, inputs) {
        return attachment_hosts::select(queries, *hosts, *attachments, maximum, registers);
    }
    if let Some(kind) = fixed_options(selector, inputs) {
        return Ok(RuntimeValue::DecisionOptions(kind));
    }
    match (selector, inputs) {
        (SelectorKind::SpentManaSources, []) => {
            spent_mana_sources(queries.activation_mana_sources(), maximum)
        }
        (SelectorKind::SpentManaSources, [_casting]) => {
            spent_mana_sources(queries.casting_mana_sources(), maximum)
        }
        (SelectorKind::ObjectsInSetByCardNames, [objects, exclude, words @ ..]) => {
            card_names::select(queries, *objects, *exclude, words, maximum, registers)
        }
        (SelectorKind::ObjectsInSetByManaValue, [objects, any, tests @ ..]) => {
            mana_value::select(queries, *objects, *any, tests, maximum, registers)
        }
        (SelectorKind::ObjectsInSetWithCardProperty, [objects, property]) => {
            select_by_card_property(queries, *objects, *property, maximum, registers)
        }
        (SelectorKind::ObjectsInSetByPower, [objects, comparison, bound]) => {
            select_by_power(queries, *objects, *comparison, *bound, maximum, registers)
        }
        (SelectorKind::ObjectsInSetWithBasicLandType, [objects]) => {
            evaluate_objects_with_basic_land_type(queries, *objects, maximum, registers)
        }
        (
            SelectorKind::ObjectsInSetWithSupertype | SelectorKind::ObjectsInSetWithoutSupertype,
            [objects, supertype],
        ) => evaluate_objects_in_set_by_supertype(
            queries, selector, *objects, *supertype, maximum, registers,
        ),
        (SelectorKind::ObjectsDealtDamage, [result]) => {
            evaluate_objects_dealt_damage(*result, maximum, registers)
        }
        (SelectorKind::ExcessDamageDealt, [result, objects]) => {
            evaluate_excess_damage(*result, *objects, registers)
        }
        (SelectorKind::DeathArrivalsOfCreaturesDamagedBySource, [source]) => {
            let source = super::object_value(registers, source.index)?;
            let objects = queries
                .death_arrivals_of_creatures_damaged_by_source(source, maximum)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (SelectorKind::UnionOfOrderedObjectSubsets, [domain, subsets @ ..]) => {
            union_of_ordered_subsets(*domain, subsets, maximum, registers)
        }
        (
            SelectorKind::ObjectsWithOwnersChosenType
            | SelectorKind::ObjectsWithControllersChosenColor,
            [objects, answers],
        ) => by_player_answer(queries, selector, *objects, *answers, maximum, registers),
        (SelectorKind::ObjectSetUnion, [first, second]) => {
            let first = object_set_value(registers, first.index)?;
            let second = object_set_value(registers, second.index)?;
            let mut seen = BTreeSet::new();
            let objects = first
                .iter()
                .chain(second)
                .filter(|object| seen.insert(*object))
                .cloned()
                .collect();
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (SelectorKind::ObjectsFromPair, [first, second]) => {
            let first = super::object_value(registers, first.index)?;
            let second = super::object_value(registers, second.index)?;
            let mut objects = vec![first.clone()];
            if first != second {
                objects.push(second.clone());
            }
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (SelectorKind::ObjectsEnchantableByObject, [source]) => {
            let source = super::object_value(registers, source.index)?;
            let objects = queries
                .enchantable_objects(source)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (SelectorKind::CounterKindsForTransfer, [donor, recipient]) => {
            evaluate_counter_kinds(queries, *donor, *recipient, maximum, registers)
        }
        (SelectorKind::CounterKindsToRemove, [donor, count, place]) => {
            evaluate_removable_kinds(queries, *donor, (*count, *place), maximum, registers)
        }
        (SelectorKind::CardNameOptions, [restriction]) => {
            restricted_names(registers, *restriction, maximum)
        }
        (SelectorKind::ColorOptions, [excluded]) => colors_except(registers, *excluded),
        (SelectorKind::ColorSubsetOptions, [mask]) => {
            u8::try_from(super::int_value(registers, mask.index)?)
                .ok()
                .filter(|mask| vizier_rules::COLOR_SUBSET_MASKS.contains(mask))
                .map(|mask| {
                    RuntimeValue::DecisionOptions(vizier_rules::ScalarChoiceKind::ColorSubset(mask))
                })
                .ok_or(EvaluationError::InvalidActionCount(i64::from(maximum)))
        }
        (SelectorKind::CardTypeOptions, [mask]) => {
            u16::try_from(super::int_value(registers, mask.index)?)
                .ok()
                .filter(|mask| vizier_rules::CARD_TYPE_SUBSET_MASKS.contains(mask))
                .map(|mask| {
                    RuntimeValue::DecisionOptions(vizier_rules::ScalarChoiceKind::CardTypeSubset(
                        mask,
                    ))
                })
                .ok_or(EvaluationError::InvalidActionCount(i64::from(maximum)))
        }
        (SelectorKind::NumberRangeOptions, [min, max]) => {
            number_range(registers, (*min, *max), maximum)
        }
        (SelectorKind::NumberPairOptions, [first, second]) => {
            number_pair(registers, (*first, *second), maximum)
        }
        (SelectorKind::PossibleBranchOptions, tests)
            if tests.len() <= usize::from(vizier_rules::MAXIMUM_POSSIBLE_BRANCHES) =>
        {
            possible_branch_options(registers, tests)
        }
        (SelectorKind::PlayerChoiceOptions, [players])
            if players.value_type == ValueType::PlayerSet =>
        {
            player_subset_options(registers, *players, maximum)
        }
        (SelectorKind::BranchOptions, [count]) => {
            u8::try_from(super::int_value(registers, count.index)?)
                .ok()
                .filter(|count| vizier_rules::BRANCH_OPTIONS.contains(count))
                .map(|count| {
                    RuntimeValue::DecisionOptions(vizier_rules::ScalarChoiceKind::Branch(count))
                })
                .ok_or(EvaluationError::InvalidActionCount(i64::from(maximum)))
        }
        (SelectorKind::LegalTargets, [ability]) => {
            let ability = ability_value(registers, ability.index)?;
            let targets = queries
                .selected_legal_targets(ability)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
            Ok(RuntimeValue::TargetSet(bounded(targets, maximum)?))
        }
        (SelectorKind::ObjectsFromTargets, [targets]) => {
            objects_from_targets(*targets, maximum, registers)
        }
        (SelectorKind::LegalTargetsInGroup, [ability, target_group]) => {
            let ability = ability_value(registers, ability.index)?;
            let target_group_value = int_value(registers, target_group.index)?;
            let target_group = u16::try_from(target_group_value)
                .ok()
                .filter(|value| *value != 0)
                .ok_or(EvaluationError::InvalidActionCount(target_group_value))?;
            let targets = queries
                .selected_legal_targets_in_group(ability, target_group)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
            Ok(RuntimeValue::TargetSet(bounded(targets, maximum)?))
        }
        (SelectorKind::PlayersInTurnOrder | SelectorKind::PlayersOfTheGame, []) => Ok(
            RuntimeValue::PlayerSet(bounded(seats(queries, selector)?, maximum)?),
        ),
        (SelectorKind::OwnersOfObjects, [objects]) => {
            // An object without an owner record names no library.
            let owners = object_set_value(registers, objects.index)?
                .iter()
                .filter_map(|object| queries.object_owner(object))
                .collect::<std::collections::BTreeSet<_>>();
            let mut players = queries.players_in_turn_order();
            players.retain(|player| owners.contains(player));
            Ok(RuntimeValue::PlayerSet(bounded(players, maximum)?))
        }
        (SelectorKind::PlayersInTurnOrderFrom, [first, step @ ..]) => {
            let first = player_value(registers, first.index)?;
            // A player who left the game has no turn to start with.
            let mut players = queries.players_in_turn_order();
            let start = players.iter().position(|player| *player == first);
            players.rotate_left(start.unwrap_or_default());
            if let [step] = step
                && int_value(registers, step.index)? < 0
                && let Some(others) = players.get_mut(1..)
            {
                others.reverse();
            }
            Ok(RuntimeValue::PlayerSet(bounded(players, maximum)?))
        }
        (SelectorKind::ObjectsByControllerInTurnOrder, [objects]) => {
            let objects = object_set_value(registers, objects.index)?;
            require_selection_bound(objects.len(), maximum)?;
            let players = queries.players_in_turn_order();
            let mut ordered = objects.to_vec();
            // The sort is stable. An object without a controller comes last.
            ordered.sort_by_cached_key(|object| {
                queries
                    .object_controller(object)
                    .and_then(|controller| players.iter().position(|player| *player == controller))
                    .unwrap_or(players.len())
            });
            Ok(RuntimeValue::ObjectSet(ordered))
        }
        (SelectorKind::TargetsByControllerInTurnOrder, [targets]) => {
            targets_by_controller(queries, *targets, maximum, registers)
        }
        (SelectorKind::TargetsDamagedBySource, [source, controller]) => {
            let source = super::object_value(registers, source.index)?;
            let controller = player_value(registers, controller.index)?;
            Ok(RuntimeValue::TargetSet(bounded(
                queries
                    .targets_damaged_by_source(source, controller)
                    .ok_or(EvaluationError::MissingSelectorQuery(selector))?,
                maximum,
            )?))
        }
        (
            SelectorKind::ObjectsInSetWithKeyword | SelectorKind::ObjectsInSetWithoutKeyword,
            [objects, keyword],
        ) => evaluate_objects_in_set_by_keyword(
            queries, selector, *objects, *keyword, maximum, registers,
        ),
        (
            SelectorKind::ObjectsInSetByCardType | SelectorKind::ObjectsInSetWithoutCardType,
            [objects, mask],
        ) => evaluate_objects_in_set_by_card_type(
            queries, selector, *objects, *mask, maximum, registers,
        ),
        (SelectorKind::ObjectsInSetByRegionCardType, [objects, mask]) => {
            let objects = object_set_value(registers, objects.index)?;
            require_selection_bound(objects.len(), maximum)?;
            let selected = filter_region_card_types(
                queries,
                selector,
                objects.iter().cloned(),
                int_value(registers, mask.index)?,
            )?;
            Ok(RuntimeValue::ObjectSet(selected))
        }
        (SelectorKind::ObjectsInSetWithColor, [objects, color]) => {
            evaluate_objects_in_set_by_color(
                queries, selector, *objects, *color, maximum, registers,
            )
        }
        (
            selector @ (SelectorKind::ObjectsInSetControlledByPlayer
            | SelectorKind::ObjectsInSetControlledByOpponent
            | SelectorKind::ObjectsInSetNotControlledByPlayer),
            [objects, player],
        ) => evaluate_objects_in_set_controlled_by_player(
            queries, selector, *objects, *player, maximum, registers,
        ),
        (SelectorKind::ObjectsInSetOwnedByPlayer, [objects, player]) => {
            let objects = object_set_value(registers, objects.index)?;
            let player = player_value(registers, player.index)?;
            let mut selected = Vec::new();
            for object in objects {
                let owner = queries
                    .object_owner(object)
                    .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
                if owner == player {
                    selected.push(object.clone());
                }
            }
            Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
        }
        (SelectorKind::ObjectsInSetWithoutTokens, [objects]) => {
            let objects = object_set_value(registers, objects.index)?;
            let selected = non_token_objects(queries, selector, objects)?;
            Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
        }
        (SelectorKind::TargetsFromObjects, [objects]) => {
            targets_from_objects(selector, *objects, maximum, registers)
        }
        (
            SelectorKind::ObjectsInSetWithOriginalExpansion
            | SelectorKind::ObjectsInSetOtherThanObject
            | SelectorKind::ObjectsInSetCreatedByObject
            | SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat,
            _,
        ) => evaluate_object_identity_filter(queries, selector, inputs, maximum, registers),
        (SelectorKind::ObjectsExiledWithObject, [source]) => {
            let source = super::object_value(registers, source.index)?;
            let cards = queries
                .cards_exiled_with(source)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
            Ok(RuntimeValue::ObjectSet(bounded(cards, maximum)?))
        }
        (SelectorKind::ObjectsInSetTappedForAbilityThisTurn, [objects, ability_source]) => {
            let objects = object_set_value(registers, objects.index)?;
            let ability_source = super::object_value(registers, ability_source.index)?;
            let selected = objects_tapped_for_ability_this_turn(queries, objects, ability_source)?;
            Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
        }
        (kind, [objects]) if filters_by_object_state(kind) => {
            let objects = object_set_value(registers, objects.index)?;
            let selected = combat_role_objects(queries, selector, objects)?;
            Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
        }
        (SelectorKind::ObjectsInSetUntapped, [objects]) => {
            let objects = object_set_value(registers, objects.index)?;
            evaluate_untapped_objects(queries, objects, maximum)
        }
        _ => Err(EvaluationError::UnsupportedOperation("Select")),
    }
}

/// Converts a set of live objects into a bounded target set.
fn targets_from_objects(
    selector: SelectorKind,
    objects: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    let targets = objects
        .iter()
        .map(|object| match object {
            ObjectReference::Live(object) => Ok(TargetRef::Object(*object)),
            ObjectReference::LastKnown(_) => Err(EvaluationError::MissingSelectorQuery(selector)),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(RuntimeValue::TargetSet(bounded(targets, maximum)?))
}

/// The targets in the turn order of the controllers of their objects.
fn targets_by_controller(
    queries: &dyn RuntimeQueries,
    targets: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let targets = target_set_value(registers, targets.index)?;
    require_selection_bound(targets.len(), maximum)?;
    let players = queries.players_in_turn_order();
    let mut ordered = targets.to_vec();
    // The sort is stable. A target without a player comes last.
    ordered.sort_by_cached_key(|target| {
        let player = match target {
            TargetRef::Player(player) => Some(*player),
            TargetRef::Object(object) => queries.object_controller(&ObjectReference::Live(*object)),
            TargetRef::Team(_) => None,
        };
        player
            .and_then(|player| players.iter().position(|other| *other == player))
            .unwrap_or(players.len())
    });
    Ok(RuntimeValue::TargetSet(ordered))
}

/// The objects of the set that have, or lack, one supertype.
fn evaluate_objects_in_set_by_supertype(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: Register,
    supertype: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let supertype =
        vizier_content_magic::Supertype::from_runtime_tag(int_value(registers, supertype.index)?)
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
    let mut selected = Vec::new();
    for object in object_set_value(registers, objects.index)? {
        if queries
            .object_has_supertype(object, supertype)
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?
            == (selector == SelectorKind::ObjectsInSetWithSupertype)
        {
            selected.push(object.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
}

/// The distinct objects among the targets. A player target names no object.
fn objects_from_targets(
    targets: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let targets = target_set_value(registers, targets.index)?;
    if targets.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: targets.len(),
            maximum,
        });
    }
    let mut seen = BTreeSet::new();
    let objects = targets
        .iter()
        .filter_map(|target| match target {
            TargetRef::Object(object) => seen
                .insert(*object)
                .then_some(ObjectReference::Live(*object)),
            TargetRef::Player(_) | TargetRef::Team(_) => None,
        })
        .collect();
    Ok(RuntimeValue::ObjectSet(objects))
}

/// The plane cards among the cards of the input set (rule 901.3).
fn evaluate_plane_cards(
    queries: &dyn RuntimeQueries,
    inputs: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let selector = SelectorKind::PlaneCardsInSet;
    let [set] = inputs else {
        return Err(EvaluationError::MissingSelectorQuery(selector));
    };
    let planes = queries
        .plane_cards(super::object_set_value(registers, set.index)?)
        .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
    Ok(RuntimeValue::ObjectSet(bounded(planes, maximum)?))
}

fn evaluate_counter_kinds(
    queries: &dyn RuntimeQueries,
    donor: Register,
    recipient: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let (TargetRef::Object(object), TargetRef::Object(recipient)) = (
        super::target_value(registers, donor.index)?,
        super::target_value(registers, recipient.index)?,
    ) else {
        return Err(EvaluationError::UnsupportedOperation(
            "Select counters of nonobject target",
        ));
    };
    if object == recipient {
        return Ok(RuntimeValue::CounterKindOptions(None));
    }
    let count =
        queries
            .object_counter_kind_count(*object)
            .ok_or(EvaluationError::MissingSelectorQuery(
                SelectorKind::CounterKindsForTransfer,
            ))?;
    if count > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            maximum,
            actual: count,
        });
    }
    Ok(RuntimeValue::CounterKindOptions(
        (count != 0).then_some(crate::state::CounterHolder::Object(*object)),
    ))
}

/// The kinds that one of several choices offers from a permanent or a
/// player (rule 122.1).
fn evaluate_removable_kinds(
    queries: &dyn RuntimeQueries,
    donor: Register,
    (count, place): (Register, Register),
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    use crate::state::CounterHolder;
    let donor = match super::target_value(registers, donor.index)? {
        TargetRef::Object(object) => CounterHolder::Object(*object),
        TargetRef::Player(player) => CounterHolder::Player(*player),
        TargetRef::Team(_) => {
            return Err(EvaluationError::UnsupportedOperation(
                "Select counters of a team",
            ));
        }
    };
    // A permanent or a player that left has no counters to remove.
    let kinds = match donor {
        CounterHolder::Object(object) => queries.object_counter_kind_count(object),
        CounterHolder::Player(player) => queries.player_counter_kind_count(player),
    };
    if int_value(registers, place.index)? >= int_value(registers, count.index)? {
        return Ok(RuntimeValue::CounterKindOptions(None));
    }
    let kinds = kinds.unwrap_or(0);
    if kinds > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            maximum,
            actual: kinds,
        });
    }
    Ok(RuntimeValue::CounterKindOptions(
        (kinds != 0).then_some(donor),
    ))
}

fn evaluate_region_selection(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    inputs: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    match (selector, inputs) {
        (SelectorKind::TopObjectsOfSetInRegion, [set, region, count]) => {
            let region = region_value(registers, region.index)?;
            let count_value = int_value(registers, count.index)?;
            let count = usize::try_from(count_value)
                .map_err(|_| EvaluationError::InvalidActionCount(count_value))?;
            let members = object_set_value(registers, set.index)?
                .iter()
                .collect::<BTreeSet<_>>();
            let ordered = queries
                .objects_in_region(region)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?
                .top(usize::MAX)
                .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?;
            let objects = ordered
                .into_iter()
                .filter(|object| members.contains(object))
                .take(count)
                .collect();
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (SelectorKind::TopObjectsThroughMatch, [region, matches, count]) => {
            let region = region_value(registers, region.index)?;
            let count = int_value(registers, count.index)?;
            let matches = object_set_value(registers, matches.index)?
                .iter()
                .collect::<BTreeSet<_>>();
            let ordered = queries
                .objects_in_region(region)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?
                .top(usize::MAX)
                .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?;
            let mut found = 0;
            let mut objects = Vec::new();
            for object in ordered {
                if found >= count {
                    break;
                }
                found += i64::from(matches.contains(&object));
                objects.push(object);
            }
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (SelectorKind::TopObjectsThroughManaValue, [region, threshold]) => {
            let region = region_value(registers, region.index)?;
            let threshold = int_value(registers, threshold.index)?;
            let ordered = queries
                .objects_in_region(region)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?
                .top(usize::MAX)
                .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?;
            let mut total = 0_i64;
            let mut objects = Vec::new();
            for object in ordered {
                if total >= threshold {
                    break;
                }
                let value = queries
                    .object_mana_value(&object)
                    .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?;
                total = total.saturating_add(value);
                objects.push(object);
            }
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (SelectorKind::TopLibraryCardsOfPlayers, _) => {
            library_tops::select(queries, inputs, maximum, registers)
        }
        (SelectorKind::ObjectsInGraveyardsOfPlayers, [players]) => {
            let players = player_set_value(registers, players.index)?;
            members_of_players(queries, selector, RegionKind::Graveyard, players, maximum)
        }
        (SelectorKind::ObjectsInHandsOfPlayers, [players]) => {
            let players = player_set_value(registers, players.index)?;
            members_of_players(queries, selector, RegionKind::Hand, players, maximum)
        }
        (SelectorKind::ObjectsInRegion, [region]) => {
            let region = region_value(registers, region.index)?;
            let objects = region_members(queries, selector, region)?;
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (SelectorKind::ObjectsInSetInRegion, [objects, region]) => {
            let objects = object_set_value(registers, objects.index)?;
            let region = region_value(registers, region.index)?;
            if objects.len() > usize::from(maximum) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: objects.len(),
                    maximum,
                });
            }
            let mut members = Vec::with_capacity(objects.len());
            for object in objects {
                if queries
                    .object_in_region(object, region)
                    .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?
                {
                    members.push(object.clone());
                }
            }
            Ok(RuntimeValue::ObjectSet(members))
        }
        (SelectorKind::ObjectsInSetInGraveyards, [objects]) => {
            let mut members = Vec::new();
            for object in object_set_value(registers, objects.index)? {
                let Some(owner) = queries.object_owner(object) else {
                    continue;
                };
                let graveyard = queries
                    .region(RegionKind::Graveyard, Some(owner))
                    .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?;
                if queries
                    .object_in_region(object, graveyard)
                    .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?
                {
                    members.push(object.clone());
                }
            }
            Ok(RuntimeValue::ObjectSet(bounded(members, maximum)?))
        }
        (SelectorKind::SourcesOfAbilities, [objects]) => {
            let mut members = Vec::new();
            for object in object_set_value(registers, objects.index)? {
                let source = queries
                    .object_ability_source(object)
                    .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?;
                if let Some(source) = source
                    && !members.contains(&source)
                {
                    members.push(source);
                }
            }
            Ok(RuntimeValue::ObjectSet(bounded(members, maximum)?))
        }
        (SelectorKind::PresentObjects, [objects]) => {
            let mut members = Vec::new();
            for object in object_set_value(registers, objects.index)? {
                // A card that left has a new incarnation (rule 400.7).
                if matches!(object, ObjectReference::Live(_)) {
                    match queries.current_object(object) {
                        RuntimeLookup::Present(_) => members.push(object.clone()),
                        RuntimeLookup::Absent => {}
                        RuntimeLookup::Unavailable => {
                            return Err(EvaluationError::UnavailableSelectorQuery(selector));
                        }
                    }
                }
            }
            Ok(RuntimeValue::ObjectSet(bounded(members, maximum)?))
        }
        (SelectorKind::ObjectsInSetCanMoveToRegion, [objects, destination, controller]) => {
            let objects = object_set_value(registers, objects.index)?;
            let destination = region_value(registers, destination.index)?;
            let controller = player_value(registers, controller.index)?;
            if objects.len() > usize::from(maximum) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: objects.len(),
                    maximum,
                });
            }
            let mut eligible = Vec::with_capacity(objects.len());
            for object in objects {
                if queries
                    .object_can_move_to_region(object, destination, controller)
                    .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?
                {
                    eligible.push(object.clone());
                }
            }
            Ok(RuntimeValue::ObjectSet(eligible))
        }
        (SelectorKind::BottomObjectsInRegion, [region, count]) => {
            let region = region_value(registers, region.index)?;
            let count_value = int_value(registers, count.index)?;
            let count = usize::try_from(count_value)
                .map_err(|_| EvaluationError::InvalidActionCount(count_value))?;
            let objects = queries
                .objects_in_region(region)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?
                .bottom(count)
                .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?;
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (SelectorKind::TopObjectsInRegion, [region, count, miller @ ..]) => {
            let region = region_value(registers, region.index)?;
            let mut count_value = int_value(registers, count.index)?;
            // A mill asks the rules that replace its number.
            if let [miller] = miller {
                let player = player_value(registers, miller.index)?;
                count_value = queries
                    .milled_number(player, count_value)
                    .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?;
            }
            let count = usize::try_from(count_value)
                .map_err(|_| EvaluationError::InvalidActionCount(count_value))?;
            let objects = queries
                .objects_in_region(region)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
            // A number above the size of the region takes all of it (rule
            // 609.3). The bound limits the cards, not the number.
            let objects = objects
                .top(count)
                .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?;
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (
            SelectorKind::ObjectsInRegionByCardType
            | SelectorKind::ObjectsInRegionWithoutCardType
            | SelectorKind::ObjectsInRegionByBasicLandType,
            [region, mask],
        ) => {
            let region = region_value(registers, region.index)?;
            let mask = int_value(registers, mask.index)?;
            let objects = matching_objects(queries, selector, region, mask)?;
            Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
        }
        (SelectorKind::ObjectsInRegionByCardTypeWithoutColor, [region, mask, color]) => {
            evaluate_objects_in_region_by_card_type_without_color(
                queries, selector, *region, *mask, *color, maximum, registers,
            )
        }
        _ => Err(EvaluationError::UnsupportedOperation("Select")),
    }
}

fn evaluate_objects_dealt_damage(
    result: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let RuntimeValue::ResolvedDamage(result) =
        super::require(registers, result.index, ValueType::DamageResult)?
    else {
        return Err(EvaluationError::UnsupportedOperation(
            "unresolved damage result",
        ));
    };
    let objects = result
        .recipients
        .iter()
        .filter_map(|recipient| match recipient.target {
            TargetRef::Object(object) if recipient.amount > 0 => {
                Some(ObjectReference::Live(object))
            }
            TargetRef::Object(_) | TargetRef::Player(_) | TargetRef::Team(_) => None,
        })
        .collect();
    Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
}

/// The work is the product of the recipients and the objects of one
/// instruction, each at most its targets.
fn evaluate_excess_damage(
    result: Register,
    objects: Register,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = super::object_set_value(registers, objects.index)?;
    let RuntimeValue::ResolvedDamage(result) =
        super::require(registers, result.index, ValueType::DamageResult)?
    else {
        return Err(EvaluationError::UnsupportedOperation(
            "unresolved damage result",
        ));
    };
    result
        .recipients
        .iter()
        .filter(|recipient| {
            matches!(recipient.target, TargetRef::Object(object)
                if objects.contains(&ObjectReference::Live(object)))
        })
        .try_fold(0_i64, |total, recipient| {
            total.checked_add(recipient.excess)
        })
        .map(RuntimeValue::Int)
        .ok_or(EvaluationError::UnsupportedOperation("excess damage"))
}

fn evaluate_tail_selection(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    inputs: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    match (selector, inputs) {
        (SelectorKind::ObjectsInSetWithLeastPower, [objects]) => {
            let objects = object_set_value(registers, objects.index)?;
            let selected = objects_with_least_power(queries, selector, objects)?;
            Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
        }
        (SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal, [players]) => {
            let players = super::player_set_value(registers, players.index)?;
            let mut greatest = None;
            let mut leader = None;
            for player in players {
                let life = queries
                    .player_life_total(*player)
                    .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
                match greatest {
                    None => {
                        greatest = Some(life);
                        leader = Some(*player);
                    }
                    Some(current) if life > current => {
                        greatest = Some(life);
                        leader = Some(*player);
                    }
                    Some(current) if life == current => leader = None,
                    Some(_) => {}
                }
            }
            Ok(RuntimeValue::PlayerSet(bounded(
                leader.into_iter().collect(),
                maximum,
            )?))
        }
        (SelectorKind::RelatedObjectsOfObject, [object, relation_kind]) => {
            evaluate_related_objects(
                queries,
                selector,
                *object,
                *relation_kind,
                maximum,
                registers,
            )
        }
        (
            SelectorKind::ObjectsInSetWithSubtype | SelectorKind::ObjectsInSetWithoutSubtype,
            [objects, subtype],
        ) => evaluate_objects_in_set_by_subtype(
            queries,
            selector,
            *objects,
            std::slice::from_ref(subtype),
            maximum,
            registers,
        ),
        (SelectorKind::ObjectsInSetWithAnySubtype, [objects, subtypes @ ..])
            if (2..=vizier_rules::MAXIMUM_SUBTYPE_ALTERNATIVES).contains(&subtypes.len()) =>
        {
            evaluate_objects_in_set_by_subtype(
                queries, selector, *objects, subtypes, maximum, registers,
            )
        }
        _ => Err(EvaluationError::UnsupportedOperation("Select")),
    }
}

fn objects_with_least_power(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: &[ObjectReference],
) -> Result<Vec<ObjectReference>, EvaluationError> {
    let mut least_power = None;
    let mut selected = Vec::new();
    for object in objects {
        let ObjectReference::Live(object_id) = object else {
            return Err(EvaluationError::InvalidObjectReference);
        };
        let power = queries
            .target_power(&TargetRef::Object(*object_id))
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
        match least_power {
            None => {
                least_power = Some(power);
                selected.push(object.clone());
            }
            Some(current) if power < current => {
                least_power = Some(power);
                selected.clear();
                selected.push(object.clone());
            }
            Some(current) if power == current => selected.push(object.clone()),
            Some(_) => {}
        }
    }
    Ok(selected)
}

fn evaluate_untapped_objects(
    queries: &dyn RuntimeQueries,
    objects: &[ObjectReference],
    maximum: u16,
) -> Result<RuntimeValue, EvaluationError> {
    let selected = objects
        .iter()
        .filter(|object| {
            queries
                .object_is_tapped(object)
                .is_some_and(|tapped| !tapped)
        })
        .cloned()
        .collect::<Vec<_>>();
    Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
}

fn evaluate_related_objects(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    object: Register,
    relation_kind: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let object = super::object_value(registers, object.index)?;
    let relation_kind = int_value(registers, relation_kind.index)?;
    let relation_kind = ObjectRelationKind::from_runtime_tag(relation_kind)
        .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
    let objects = queries
        .related_objects(object, relation_kind)
        .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
    Ok(RuntimeValue::ObjectSet(bounded(objects, maximum)?))
}

fn evaluate_objects_in_set_by_subtype(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: Register,
    subtypes: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    if selector == SelectorKind::ObjectsInSetWithAnySubtype {
        check_input_bound(objects, maximum)?;
    }
    let required = selector != SelectorKind::ObjectsInSetWithoutSubtype;
    let mut selected = Vec::new();
    for object in objects {
        let mut present = false;
        for subtype in subtypes {
            let subtype = super::require(registers, subtype.index, ValueType::Subtype)?;
            present = match subtype {
                RuntimeValue::CreatureType(id) => queries.object_has_subtype_id(object, *id),
                RuntimeValue::CreatureTypes(ids) => queries.object_has_any_subtype_id(object, ids),
                RuntimeValue::Subtype(name) => queries.object_has_subtype(object, name),
                _ => return Err(EvaluationError::MissingSelectorQuery(selector)),
            }
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
            if present {
                break;
            }
        }
        if present == required {
            selected.push(object.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
}

fn evaluate_objects_with_basic_land_type(
    queries: &dyn RuntimeQueries,
    objects: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    check_input_bound(objects, maximum)?;
    let mut selected = Vec::new();
    for object in objects {
        for land_type in vizier_content_magic::BasicLandType::ALL {
            if queries
                .object_has_subtype(object, land_type.oracle_name())
                .ok_or(EvaluationError::MissingSelectorQuery(
                    SelectorKind::ObjectsInSetWithBasicLandType,
                ))?
            {
                selected.push(object.clone());
                break;
            }
        }
    }
    Ok(RuntimeValue::ObjectSet(selected))
}

fn select_by_card_property(
    queries: &dyn RuntimeQueries,
    objects: Register,
    property: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let candidates = object_set_value(registers, objects.index)?;
    check_input_bound(candidates, maximum)?;
    let missing =
        || EvaluationError::MissingSelectorQuery(SelectorKind::ObjectsInSetWithCardProperty);
    let property =
        vizier_rules::CardProperty::from_runtime_tag(int_value(registers, property.index)?)
            .ok_or_else(missing)?;
    let mut selected = Vec::new();
    for candidate in candidates {
        if queries
            .object_has_card_property(candidate, property)
            .ok_or_else(missing)?
        {
            selected.push(candidate.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(selected))
}

fn select_by_power(
    queries: &dyn RuntimeQueries,
    objects: Register,
    comparison: Register,
    bound: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    check_input_bound(objects, maximum)?;
    let missing = || EvaluationError::MissingSelectorQuery(SelectorKind::ObjectsInSetByPower);
    let comparison = u8::try_from(int_value(registers, comparison.index)?)
        .ok()
        .and_then(IntegerComparison::from_tag)
        .ok_or_else(missing)?;
    let bound = int_value(registers, bound.index)?;
    let mut selected = Vec::new();
    for object in objects {
        if comparison.holds(queries.object_power(object).ok_or_else(missing)?, bound) {
            selected.push(object.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(selected))
}

fn union_of_ordered_subsets(
    domain: Register,
    subsets: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let domain = object_set_value(registers, domain.index)?;
    check_input_bound(domain, maximum)?;
    let mut slices = [&[][..]; vizier_rules::MAXIMUM_OBJECT_SUBSETS];
    let slices = slices
        .get_mut(..subsets.len())
        .ok_or(EvaluationError::UnsupportedOperation(
            "ordered object subsets",
        ))?;
    for (slice, subset) in slices.iter_mut().zip(subsets) {
        *slice = object_set_value(registers, subset.index)?;
        check_input_bound(slice, maximum)?;
    }
    let mut merged = Vec::new();
    for object in domain {
        let mut included = false;
        for remaining in &mut *slices {
            if let [head, tail @ ..] = *remaining
                && head == object
            {
                *remaining = tail;
                included = true;
            }
        }
        if included {
            merged.push(object.clone());
        }
    }
    if slices.iter().any(|remaining| !remaining.is_empty()) {
        return Err(EvaluationError::InvalidObjectReference);
    }
    Ok(RuntimeValue::ObjectSet(merged))
}

fn check_input_bound(objects: &[ObjectReference], maximum: u16) -> Result<(), EvaluationError> {
    if objects.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum,
        });
    }
    Ok(())
}

pub fn evaluate_objects_sharing_attached_creature_type(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: Register,
    aura: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    let aura = super::object_value(registers, aura.index)?;
    let attached = queries
        .attachment_information(aura)
        .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
    let mut selected = Vec::new();
    for object in objects {
        let mut shares = false;
        for host in &attached {
            if object == host {
                shares = true;
                break;
            }
            if queries
                .objects_share_creature_type(object, host)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?
            {
                shares = true;
                break;
            }
        }
        if shares {
            selected.push(object.clone());
        }
    }
    // The named host remains the affected object even if it has ceased to be
    // a creature. A departed incarnation supplies information only.
    for host in attached {
        if matches!(host, ObjectReference::Live(_)) && !objects.contains(&host) {
            let battlefield = queries
                .region(vizier_rules::RegionKind::Battlefield, None)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
            if queries
                .object_in_region(&host, battlefield)
                .ok_or(EvaluationError::MissingSelectorQuery(selector))?
            {
                selected.push(host);
            }
        }
    }
    Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
}

fn non_token_objects(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: &[ObjectReference],
) -> Result<Vec<ObjectReference>, EvaluationError> {
    let mut selected = Vec::new();
    for object in objects {
        let is_token = queries
            .object_is_token(object)
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
        if !is_token {
            selected.push(object.clone());
        }
    }
    Ok(selected)
}

fn evaluate_object_identity_filter(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    inputs: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let (objects, operand) = match inputs {
        [objects, operand] => (object_set_value(registers, objects.index)?, operand),
        _ => return Err(EvaluationError::UnsupportedOperation("Select")),
    };
    let selected = match selector {
        SelectorKind::ObjectsInSetCreatedByObject
        | SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat => {
            if objects.len() > usize::from(maximum) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: objects.len(),
                    maximum,
                });
            }
            let reference = super::object_value(registers, operand.index)?;
            let mut selected = Vec::new();
            for object in objects {
                let matches = match selector {
                    SelectorKind::ObjectsInSetCreatedByObject => {
                        queries.object_was_created_by(object, reference)
                    }
                    SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat => {
                        queries.object_was_blocked_only_by_this_combat(object, reference)
                    }
                    _ => unreachable!("object relationship filter"),
                };
                if matches.ok_or(EvaluationError::MissingSelectorQuery(selector))? {
                    selected.push(object.clone());
                }
            }
            selected
        }
        SelectorKind::ObjectsInSetWithOriginalExpansion => {
            let raw = u64::try_from(int_value(registers, operand.index)?)
                .map_err(|_| EvaluationError::UnsupportedOperation("Select"))?;
            let expansion = vizier_content_magic::ExpansionCode::from_raw(raw)
                .map_err(|_| EvaluationError::UnsupportedOperation("Select"))?;
            let mut selected = Vec::new();
            for object in objects {
                let present = queries
                    .object_has_original_expansion(object, expansion)
                    .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
                if present {
                    selected.push(object.clone());
                }
            }
            selected
        }
        SelectorKind::ObjectsInSetOtherThanObject => {
            let excluded = super::object_value(registers, operand.index)?;
            objects
                .iter()
                .filter(|object| *object != excluded)
                .cloned()
                .collect()
        }
        _ => return Err(EvaluationError::UnsupportedOperation("Select")),
    };
    Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
}

/// Selectors that keep the objects of a set whose own state matches.
const fn filters_by_object_state(selector: SelectorKind) -> bool {
    matches!(
        selector,
        SelectorKind::ObjectsInSetAttacking
            | SelectorKind::ObjectsInSetBlocking
            | SelectorKind::ObjectsInSetUntapped
            | SelectorKind::ObjectsInSetTapped
            | SelectorKind::ObjectsThatMayBeGivenUp
    )
}

fn combat_role_objects(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: &[ObjectReference],
) -> Result<Vec<ObjectReference>, EvaluationError> {
    let mut selected = Vec::new();
    for object in objects {
        let matches = match selector {
            SelectorKind::ObjectsInSetAttacking => queries.object_is_attacking(object),
            SelectorKind::ObjectsInSetBlocking => queries.object_is_blocking(object),
            SelectorKind::ObjectsInSetUntapped => queries.object_is_untapped(object),
            SelectorKind::ObjectsInSetTapped => queries.object_is_tapped(object),
            // A query without the restrictions on the cause keeps each object.
            SelectorKind::ObjectsThatMayBeGivenUp => {
                Some(queries.object_may_be_given_up(object) != Some(false))
            }
            _ => unreachable!("object-state selector"),
        }
        .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
        if matches {
            selected.push(object.clone());
        }
    }
    Ok(selected)
}

fn objects_tapped_for_ability_this_turn(
    queries: &dyn RuntimeQueries,
    objects: &[ObjectReference],
    ability_source: &ObjectReference,
) -> Result<Vec<ObjectReference>, EvaluationError> {
    let mut selected = Vec::new();
    for object in objects {
        if queries
            .object_was_tapped_for_ability_this_turn(object, ability_source)
            .ok_or(EvaluationError::MissingSelectorQuery(
                SelectorKind::ObjectsInSetTappedForAbilityThisTurn,
            ))?
        {
            selected.push(object.clone());
        }
    }
    Ok(selected)
}

fn evaluate_objects_in_set_by_card_type(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: Register,
    mask: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    let card_types = region_card_types(int_value(registers, mask.index)?)?;
    let mut selected = Vec::new();
    for object in objects {
        let mut matches = false;
        for card_type in &card_types {
            matches = match card_type {
                RegionCardType::Permanent(kind) => queries.object_has_permanent_type(object, *kind),
                RegionCardType::Battle | RegionCardType::Instant | RegionCardType::Sorcery => {
                    queries.object_has_any_region_card_type(object, std::slice::from_ref(card_type))
                }
            }
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
            if matches {
                break;
            }
        }
        if matches == (selector == SelectorKind::ObjectsInSetByCardType) {
            selected.push(object.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
}

fn evaluate_objects_in_set_by_color(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: Register,
    color: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    let colors = u8::try_from(int_value(registers, color.index)?)
        .ok()
        .and_then(|bits| vizier_content_magic::ColorSet::from_bits(bits).ok())
        .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
    let mut selected = Vec::new();
    for object in objects {
        if queries
            .object_has_any_colors(object, colors)
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?
        {
            selected.push(object.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
}

fn evaluate_objects_in_set_controlled_by_player(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: Register,
    player: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    let player = player_value(registers, player.index)?;
    if selector == SelectorKind::ObjectsInSetNotControlledByPlayer {
        let selected = vizier_engine::target_filter::controlled_by_other(
            objects.iter().cloned(),
            &player,
            |object| {
                queries
                    .object_controller(object)
                    .map(Some)
                    .ok_or(EvaluationError::MissingSelectorQuery(selector))
            },
        )?;
        return Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?));
    }
    let mut selected = Vec::new();
    for object in objects {
        let controller = queries
            .object_controller(object)
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
        if (selector == SelectorKind::ObjectsInSetControlledByPlayer && controller == player)
            || (selector == SelectorKind::ObjectsInSetControlledByOpponent
                && queries
                    .players_are_opponents(player, controller)
                    .ok_or(EvaluationError::MissingSelectorQuery(selector))?)
        {
            selected.push(object.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
}

/// The players in turn order, with or without those who have left.
fn seats(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
) -> Result<Vec<vizier_core::PlayerId>, EvaluationError> {
    if selector == SelectorKind::PlayersOfTheGame {
        queries
            .players_of_the_game()
            .ok_or(EvaluationError::UnavailableSelectorQuery(selector))
    } else {
        Ok(queries.players_in_turn_order())
    }
}

fn evaluate_objects_in_set_by_keyword(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: Register,
    keyword: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    let keyword = granted_keyword(int_value(registers, keyword.index)?)?;
    let required = selector == SelectorKind::ObjectsInSetWithKeyword;
    let mut selected = Vec::new();
    for object in objects {
        let present = queries
            .object_has_keyword(object, keyword)
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
        if present == required {
            selected.push(object.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(bounded(selected, maximum)?))
}

fn matching_objects(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    region: crate::state::ObjectLocation,
    mask: i64,
) -> Result<Vec<ObjectReference>, EvaluationError> {
    let objects = region_members(queries, selector, region)?;
    match selector {
        SelectorKind::ObjectsInRegionByCardType | SelectorKind::ObjectsInRegionWithoutCardType => {
            filter_region_card_types(queries, selector, objects, mask)
        }
        SelectorKind::ObjectsInRegionByBasicLandType => {
            let land_types = basic_land_types(mask)?;
            let mut selected = Vec::new();
            for object in objects {
                let mut matches = false;
                for land_type in &land_types {
                    matches |= queries
                        .object_has_basic_land_type(&object, *land_type)
                        .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
                }
                if matches {
                    selected.push(object);
                }
            }
            Ok(selected)
        }
        _ => Err(EvaluationError::UnsupportedOperation("Select")),
    }
}

/// The card types that a mask names. "Permanent card" includes battles, so a
/// mask can name a type that has no `PermanentType` (rule 110.4a).
fn region_card_types(mask: i64) -> Result<Vec<RegionCardType>, EvaluationError> {
    let bits = u8::try_from(mask)
        .ok()
        .filter(|bits| *bits != 0)
        .ok_or(EvaluationError::InvalidPermanentTypeMask(mask))?;
    Ok(RegionCardType::ALL
        .into_iter()
        .filter(|kind| bits & kind.runtime_bit() != 0)
        .collect())
}

fn filter_region_card_types(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: impl IntoIterator<Item = ObjectReference>,
    mask: i64,
) -> Result<Vec<ObjectReference>, EvaluationError> {
    let card_types = region_card_types(mask)?;
    let include = selector != SelectorKind::ObjectsInRegionWithoutCardType;
    let mut selected = Vec::new();
    for object in objects {
        if queries
            .object_has_any_region_card_type(&object, &card_types)
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?
            == include
        {
            selected.push(object);
        }
    }
    Ok(selected)
}

/// The cards in one kind of zone of each player, in the order of the players.
fn members_of_players(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    kind: RegionKind,
    players: &[vizier_core::PlayerId],
    maximum: u16,
) -> Result<RuntimeValue, EvaluationError> {
    require_selection_bound(players.len(), MAXIMUM_BOUNDED_ITEMS)?;
    let mut owners = BTreeSet::new();
    let mut selected = Vec::new();
    for &player in players {
        if !owners.insert(player) {
            continue;
        }
        let region = queries
            .region(kind, Some(player))
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
        let members = region_members(queries, selector, region)?;
        require_selection_bound(selected.len().saturating_add(members.len()), maximum)?;
        selected.extend(members);
    }
    Ok(RuntimeValue::ObjectSet(selected))
}

fn require_selection_bound(actual: usize, maximum: u16) -> Result<(), EvaluationError> {
    if actual > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded { actual, maximum });
    }
    Ok(())
}

fn region_members(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    region: crate::state::ObjectLocation,
) -> Result<Vec<ObjectReference>, EvaluationError> {
    queries
        .objects_in_region(region)
        .ok_or(EvaluationError::MissingSelectorQuery(selector))?
        .into_members()
        .ok_or(EvaluationError::UnavailableSelectorQuery(selector))
}

fn evaluate_objects_in_region_by_card_type_without_color(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    region: Register,
    mask: Register,
    color: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let region = region_value(registers, region.index)?;
    let mask = int_value(registers, mask.index)?;
    let color = u8::try_from(int_value(registers, color.index)?)
        .ok()
        .and_then(ManaColor::from_runtime_bit)
        .ok_or(EvaluationError::InvalidColorMask(int_value(
            registers,
            color.index,
        )?))?;
    let objects = matching_objects(
        queries,
        SelectorKind::ObjectsInRegionByCardType,
        region,
        mask,
    )?;
    let mut selected = Vec::new();
    for object in objects {
        let has_color = queries
            .object_has_color(&object, color)
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
        if !has_color {
            selected.push(object);
        }
    }
    if selected.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: selected.len(),
            maximum,
        });
    }
    Ok(RuntimeValue::ObjectSet(selected))
}

fn bounded<T>(values: Vec<T>, maximum: u16) -> Result<Vec<T>, EvaluationError> {
    require_selection_bound(values.len(), maximum)?;
    Ok(values)
}

fn evaluate_enchantable_objects(
    queries: &dyn RuntimeQueries,
    objects: Register,
    aura: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let selector = SelectorKind::ObjectsInSetEnchantableByObject;
    let aura = super::object_value(registers, aura.index)?;
    let objects = object_set_value(registers, objects.index)?;
    let mut chosen = Vec::new();
    for object in objects {
        if queries
            .aura_can_attach(aura, object)
            .ok_or(EvaluationError::MissingSelectorQuery(selector))?
        {
            chosen.push(object.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(bounded(chosen, maximum)?))
}

fn possible_branch_options(
    registers: &RegisterFile,
    tests: &[Register],
) -> Result<RuntimeValue, EvaluationError> {
    let mut mask = 0_u8;
    for (place, test) in tests.iter().enumerate() {
        if super::bool_value(registers, test.index)? {
            mask |= 1 << place;
        }
    }
    Ok(RuntimeValue::DecisionOptions(
        vizier_rules::ScalarChoiceKind::BranchSubset(mask),
    ))
}

fn player_subset_options(
    registers: &RegisterFile,
    players: Register,
    maximum: u16,
) -> Result<RuntimeValue, EvaluationError> {
    let mut mask = 0_u16;
    for player in player_set_value(registers, players.index)? {
        let bit = u16::try_from(player.0)
            .ok()
            .filter(|index| u32::from(*index) < vizier_rules::PLAYER_SUBSET_BITS)
            .ok_or(EvaluationError::InvalidActionCount(i64::from(maximum)))?;
        mask |= 1 << bit;
    }
    Ok(RuntimeValue::DecisionOptions(
        vizier_rules::ScalarChoiceKind::PlayerSubset(mask),
    ))
}

#[cfg(any(test, feature = "test-support"))]
#[path = "evaluator_selection_shared_type_tests.rs"]
pub mod shared_type_tests;

/// Resolve a player's answer by its APNAP position. Build the index once
/// per selection and borrow the ordered answers, including repeated values.
fn by_player_answer(
    queries: &dyn RuntimeQueries,
    selector: SelectorKind,
    objects: Register,
    answers: Register,
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let missing = || EvaluationError::MissingSelectorQuery(selector);
    let objects = object_set_value(registers, objects.index)?;
    check_input_bound(objects, maximum)?;
    let players = queries.players_in_turn_order();
    let count = players.len();
    let positions = players
        .into_iter()
        .enumerate()
        .map(|(index, player)| (player, index))
        .collect::<std::collections::BTreeMap<_, _>>();
    if count == 0 || count != positions.len() || count > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return Err(missing());
    }
    let mut selected = Vec::new();
    let answers = super::require(registers, answers.index, answers.value_type)?;
    match (selector, answers) {
        (SelectorKind::ObjectsWithOwnersChosenType, RuntimeValue::CreatureTypes(ids))
            if ids.len() == count =>
        {
            for object in objects {
                let owner = queries.object_owner(object).ok_or_else(missing)?;
                let index = *positions.get(&owner).ok_or_else(missing)?;
                if queries
                    .object_has_subtype_id(object, ids[index])
                    .ok_or_else(missing)?
                {
                    selected.push(object.clone());
                }
            }
        }
        (SelectorKind::ObjectsWithControllersChosenColor, RuntimeValue::PlayerColors(colors))
            if colors.len() == count =>
        {
            for object in objects {
                let controller = queries.object_controller(object).ok_or_else(missing)?;
                let index = *positions.get(&controller).ok_or_else(missing)?;
                if queries
                    .object_has_color(object, super::chosen_color(colors[index]))
                    .ok_or_else(missing)?
                {
                    selected.push(object.clone());
                }
            }
        }
        _ => return Err(missing()),
    }
    Ok(RuntimeValue::ObjectSet(selected))
}
