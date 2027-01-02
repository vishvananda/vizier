//! Generic resolution-time object choices owned by stack abilities.

#[cfg(test)]
#[path = "resolution_object_choice_tests.rs"]
pub(super) mod tests;

use vizier_content_magic::{AbilityDefinition, AbilityZone, ResolutionObjectChoiceDefinition};
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::trigger_reference::resolution_trigger_player;
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ObjectReference, StackAbilityState, TargetRef, ZoneKind};

pub(super) fn choice(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
) -> Option<(PlayerId, Vec<ObjectId>, bool)> {
    let choice = definition.resolution_object_choice.as_ref()?;
    // Paid activation objects describe costs, not an answer to the later
    // resolution decision. Keep that prefix separate even after a sacrifice
    // has replaced its live reference with last-known information.
    let locked_cost_object_count = if ability.activation_cost.is_some() {
        super::additional_cost::additional_cost_object_choice_count(
            &definition.additional_costs,
            &ability.choices,
            0,
        )?
    } else {
        0
    };
    if ability.choices.ordered_objects.len() > locked_cost_object_count {
        return None;
    }
    if let Some(hosts) = super::aura_reattachment::candidates(
        engine.rules_query(),
        definition,
        ability.controller,
        &ability.source,
        &ability.choices,
    ) {
        return Some((ability.controller, hosts, false));
    }
    let program = engine
        .pack
        .catalog()
        .program(definition.programs.resolution?)?;
    if vizier_content_magic::inspected_library_hand::decode(program).is_some() {
        return None;
    }
    if super::program_action::contains(&program.operations, vizier_rules::ActionKind::MeldObjects) {
        let attacking = super::meld::attacking(program)?;
        let candidates = super::meld::candidates(
            engine.rules_query(),
            &ability.source,
            ability.controller,
            definition.id,
            attacking,
        )?;
        let candidates = candidates
            .into_iter()
            .filter_map(|reference| match reference {
                ObjectReference::Live(id) => Some(id),
                ObjectReference::LastKnown(_) => None,
            })
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            return None;
        }
        return Some((ability.controller, candidates, false));
    }
    let source_player =
        resolution_trigger_player(engine.rules_query(), ability, choice.source_player)?;
    let chooser = resolution_trigger_player(engine.rules_query(), ability, choice.chooser)?;
    let candidates = if super::bolster::is_program(engine, ability.program) {
        super::bolster::candidates(engine, source_player).ok()?
    } else if definition.trigger.as_ref().is_some_and(|trigger| {
        trigger.intervening_condition
            == Some(vizier_content_magic::TriggerConditionDefinition::SoulbondAvailable)
    }) {
        let Some(crate::state::TypedValue::Object(entering)) = ability.captured.first() else {
            return None;
        };
        let ObjectReference::Live(source) = ability.source else {
            return Some((chooser, Vec::new(), true));
        };
        super::soulbond::partners(
            engine.into(),
            &TargetRef::Object(source),
            entering,
            ability.controller,
        )
        .ok()?
        .into_iter()
        .filter_map(|target| match target {
            TargetRef::Object(object) => Some(object),
            TargetRef::Player(_) | TargetRef::Team(_) => None,
        })
        .collect()
    } else {
        let mut found = candidates(engine.rules_query(), source_player, &ability.source, choice)?;
        if choice.predicate_zone() == Some(AbilityZone::Library) {
            super::library_search_act::restrict(engine.rules_query(), chooser, &mut found);
        }
        found
    };
    let candidates = if super::champion::is_entry(program) {
        candidates
            .into_iter()
            .filter(|object| {
                ability.source != ObjectReference::Live(*object)
                    && engine.controller(*object) == Some(ability.controller)
            })
            .collect()
    } else if candidates.len() == 1
        && super::program_action::contains(&program.operations, vizier_rules::ActionKind::Amass)
    {
        // The only Army takes the counters without a question (rule 701.47a).
        Vec::new()
    } else {
        candidates
    };
    Some((chooser, candidates, choice.minimum == 0))
}

fn candidates(
    engine: RulesQuery<'_>,
    source_controller: PlayerId,
    source: &ObjectReference,
    choice: &ResolutionObjectChoiceDefinition,
) -> Option<Vec<ObjectId>> {
    let mut objects = eligible_candidates(engine, source_controller, source, choice)?;
    objects.sort_unstable();
    Some(objects)
}

pub(super) fn eligible_candidates(
    engine: RulesQuery<'_>,
    source_controller: PlayerId,
    source: &ObjectReference,
    choice: &ResolutionObjectChoiceDefinition,
) -> Option<Vec<ObjectId>> {
    let location = match choice.predicate_zone()? {
        AbilityZone::Library => engine.location(ZoneKind::Library, Some(source_controller)),
        AbilityZone::Hand => engine.location(ZoneKind::Hand, Some(source_controller)),
        AbilityZone::Graveyard => engine.location(ZoneKind::Graveyard, Some(source_controller)),
        AbilityZone::Battlefield => engine.location(ZoneKind::Battlefield, None),
        AbilityZone::Exile => engine.location(ZoneKind::Exile, None),
        AbilityZone::Command => engine.location(ZoneKind::Command, None),
        AbilityZone::Ante => engine.location(ZoneKind::Ante, None),
        AbilityZone::Any | AbilityZone::Stack | AbilityZone::Sideboard => return None,
    };
    Some(
        engine
            .objects_in(location)
            .iter()
            .copied()
            .filter(|object| {
                super::query_transmute::matches(
                    engine,
                    &choice.predicate,
                    source_controller,
                    source,
                    &TargetRef::Object(*object),
                )
            })
            .collect(),
    )
}

pub(super) fn selects_from_library(definition: &AbilityDefinition) -> bool {
    definition
        .resolution_object_choice
        .as_deref()
        .and_then(ResolutionObjectChoicePredicateZone::predicate_zone)
        == Some(AbilityZone::Library)
}

/// Inspect only the candidates of a typed library choice, for its decision authority.
pub(super) fn current_library_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let ability = engine.rules_query().resolution_ability(stack_object)?;
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let selection = definition.resolution_object_choice.as_deref()?;
    if selection.predicate_zone()? != AbilityZone::Library {
        return None;
    }
    let (player, candidates, _) = choice(engine, &ability, definition)?;
    Some((player, candidates))
}

/// Find the recorded card again on a copy, where the finish of the choice asks
/// the question of its entry. `None` is an ability with no such choice.
pub(super) fn replay_library(
    view: &MagicEngine,
    copy: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    found: &[ObjectId],
) -> Option<MagicOutcome> {
    current_library_choice(view, stack_object)?;
    let [card] = found else {
        return None;
    };
    Some(finish(copy, meta, stack_object, Some(*card)))
}

pub(super) fn current_object_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>, bool)> {
    let ability = engine.rules_query().resolution_ability(stack_object)?;
    let definition = engine.pack.catalog().ability(ability.definition)?;
    choice(engine, &ability, definition)
}

/// The search that the answer to this choice ends: the chooser looked at the
/// whole of their own library, also when no card is found (rules 701.23a and
/// 701.23b). A program with its own search records it there.
pub(super) fn searched(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Option<crate::state::MagicEventKind> {
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let choice = definition.resolution_object_choice.as_deref()?;
    if choice.predicate_zone()? != AbilityZone::Library {
        return None;
    }
    let program = engine
        .pack
        .catalog()
        .program(definition.programs.resolution?)?;
    if super::program_action::contains(&program.operations, vizier_rules::ActionKind::SearchRegion)
        || vizier_content_magic::inspected_library_hand::decode(program).is_some()
    {
        return None;
    }
    let query = engine.rules_query();
    let owner = resolution_trigger_player(query, ability, choice.source_player)?;
    let chooser = resolution_trigger_player(query, ability, choice.chooser)?;
    (owner == chooser && query.player_is_playing(chooser))
        .then(|| super::library_search_act::performed(query, chooser))
        .flatten()
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    let Some(ability) = engine
        .rules_query()
        .resolution_ability(stack_object)
        .map(std::borrow::Cow::into_owned)
    else {
        return super::command::faulted(EngineFault::StackObject);
    };
    let Some(definition) = engine.pack.catalog().ability(ability.definition).cloned() else {
        return super::command::faulted(EngineFault::AbilityDefinition);
    };
    let Some((_, candidates, optional)) = choice(engine, &ability, &definition) else {
        return super::command::faulted(EngineFault::AbilityDefinition);
    };
    if selected.is_some_and(|object| !candidates.contains(&object))
        || selected.is_none() && !optional
    {
        return super::command::rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut choices = ability.choices.clone();
    choices.ordered_objects = selected.into_iter().map(ObjectReference::Live).collect();
    engine.resolve_stack_ability_object_choice_outcome(meta, stack_object, choices)
}

trait ResolutionObjectChoicePredicateZone {
    fn predicate_zone(&self) -> Option<AbilityZone>;
}

impl ResolutionObjectChoicePredicateZone for ResolutionObjectChoiceDefinition {
    fn predicate_zone(&self) -> Option<AbilityZone> {
        match &self.predicate {
            vizier_content_magic::TargetPredicate::SourceControllerLibraryCardWithSourceManaValue
            | vizier_content_magic::TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue => {
                Some(AbilityZone::Library)
            }
            vizier_content_magic::TargetPredicate::ZoneCards { zone, .. }
            | vizier_content_magic::TargetPredicate::SourceControllerZoneCardsWithAnySubtype { zone, .. }
            | vizier_content_magic::TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { zone, .. }
            | vizier_content_magic::TargetPredicate::SourceControllerZoneCards { zone, .. }
            | vizier_content_magic::TargetPredicate::SourceControllerZoneCardsWithColors {
                zone, ..
            } => Some(*zone),
            vizier_content_magic::TargetPredicate::PermanentTypes(_)
            | vizier_content_magic::TargetPredicate::PermanentSubtypes(_)
            | vizier_content_magic::TargetPredicate::PermanentTypesOrSubtypes { .. }
            | vizier_content_magic::TargetPredicate::PermanentCharacteristics { .. }
            | vizier_content_magic::TargetPredicate::SourceControllerPermanentTypes(_) => {
                Some(AbilityZone::Battlefield)
            }
            _ => None,
        }
    }
}
