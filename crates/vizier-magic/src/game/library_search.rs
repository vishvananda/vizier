use std::borrow::Cow;
use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::query::{AbilityTargetQueries, RulesQuery};
use super::resolve::{InstantResolutionEffects, start_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    MagicEventKind, ObjectLocation, ObjectReference, RuleTag, RulesSource, SpellState,
    StackAbilityState, TargetRef, ZoneChangeRequest, ZoneKind,
};

#[cfg(test)]
#[path = "library_search_schedule_tests.rs"]
pub(super) mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SearchPlan {
    decision_player: PlayerId,
    source: ObjectLocation,
    destination: ObjectLocation,
    shuffle_player: PlayerId,
    count: u16,
    minimum: u16,
    reveal: bool,
}

pub(super) struct AbilitySearchPlan {
    pub(super) requests: Vec<ZoneChangeRequest>,
    pub(super) after: Vec<MagicEventKind>,
}

pub(super) fn handles(effects: &[ProgramEffect]) -> bool {
    matches!(
        effects,
        [
            ProgramEffect::CoreAction(CoreActionEffect::SearchRegion { .. }),
            ProgramEffect::CoreAction(CoreActionEffect::ShuffleLibrary(shuffle))
        ] | [
            ProgramEffect::CoreAction(CoreActionEffect::SearchRegion { .. }),
            ProgramEffect::CoreAction(CoreActionEffect::ShuffleLibrary(shuffle)),
            ProgramEffect::ScheduleProgram { .. },
        ] if shuffle.excluded.is_empty()
    )
}

fn plan_from_effects(engine: RulesQuery<'_>, effects: &[ProgramEffect]) -> Option<SearchPlan> {
    match effects {
        [
            ProgramEffect::CoreAction(CoreActionEffect::SearchRegion {
                library_owner,
                decision_player,
                source,
                destination,
                count,
            }),
            ProgramEffect::CoreAction(CoreActionEffect::ShuffleLibrary(
                crate::state::LibraryShuffle {
                    player: shuffle_player,
                    excluded,
                },
            )),
        ]
        | [
            ProgramEffect::CoreAction(CoreActionEffect::SearchRegion {
                library_owner,
                decision_player,
                source,
                destination,
                count,
            }),
            ProgramEffect::CoreAction(CoreActionEffect::ShuffleLibrary(
                crate::state::LibraryShuffle {
                    player: shuffle_player,
                    excluded,
                },
            )),
            ProgramEffect::ScheduleProgram { .. },
        ] if *source == engine.location(ZoneKind::Library, Some(*library_owner))
            && *shuffle_player == *library_owner
            && excluded.is_empty() =>
        {
            Some(SearchPlan {
                decision_player: *decision_player,
                source: *source,
                destination: *destination,
                shuffle_player: *shuffle_player,
                count: *count,
                minimum: *count,
                reveal: false,
            })
        }
        _ => None,
    }
}

fn current_plan<'a>(
    engine: RulesQuery<'a>,
    stack_object: ObjectId,
    spell: &SpellState,
) -> Option<(
    SearchPlan,
    Cow<'a, vizier_content_magic::AbilityDefinition>,
    Option<ProgramEffect>,
)> {
    if engine.stack_spell(stack_object)? != spell {
        return None;
    }
    let ability = engine.resolving_spell_ability(stack_object)?;
    let (program, verification) = engine.pack.verified_program(spell.program)?;
    let parameters =
        super::resolve::spell_program_inputs(program, &ability, &spell.choices, spell.controller)?;
    let queries = AbilityTargetQueries {
        observation: crate::game::query::TargetObservation::default(),
        query: engine,
        ability: ability.id,
        groups: &ability.targets,
        choices: &spell.choices,
        source_controller: spell.controller,
        source: ObjectReference::Live(stack_object),
        variables: Some(&spell.choices.variables),
        settled: None,
    };
    let effects = super::evaluator::evaluate_verified(
        &queries,
        engine.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .ok()?;
    let plan = plan_from_effects(engine, &effects)?;
    let scheduled = effects.get(2).cloned();
    Some((plan, ability, scheduled))
}

fn current_ability_plan(engine: RulesQuery<'_>, ability: &StackAbilityState) -> Option<SearchPlan> {
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let effects =
        super::triggers::stack_effects(engine, ability, definition, true, None, &ability.choices)
            .ok()?;
    plan_from_effects(engine, &effects)
}

fn choice(
    engine: RulesQuery<'_>,
    stack_object: ObjectId,
    spell: &SpellState,
) -> Option<(SearchPlan, Vec<ObjectId>)> {
    let (mut plan, ability, _) = current_plan(engine, stack_object, spell)?;
    if let Some(choice) = ability.resolution_object_choice.as_ref() {
        if choice.maximum > plan.count || choice.minimum > choice.maximum {
            return None;
        }
        plan.count = choice.maximum;
        plan.minimum = choice.minimum;
        plan.reveal = choice.reveal;
    }
    // Only cards the ability's own choice admits may be found, so a filtered
    // search never offers an illegal card.
    let mut candidates = engine
        .objects_in(plan.source)
        .iter()
        .copied()
        .filter(|object| {
            ability
                .resolution_object_choice
                .as_ref()
                .is_none_or(|choice| {
                    super::query::predicate_matches(
                        engine,
                        &choice.predicate,
                        spell.controller,
                        None,
                        &TargetRef::Object(*object),
                    )
                })
        })
        .collect::<Vec<_>>();
    super::library_search_act::restrict(engine, plan.decision_player, &mut candidates);
    sort_inspected_candidates(engine, &mut candidates);
    Some((plan, candidates))
}

/// Whether `finish_declined` completes the resolution of this object.
pub(super) fn completes(query: RulesQuery<'_>, stack_object: ObjectId) -> bool {
    query.resolution_ability(stack_object).map_or_else(
        || {
            query
                .stack_spell(stack_object)
                .is_some_and(|spell| choice(query, stack_object, spell).is_some())
        },
        |ability| ability_choice(query, &ability).is_some(),
    )
}

fn ability_choice(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
) -> Option<(SearchPlan, Vec<ObjectId>)> {
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let mut plan = current_ability_plan(engine, ability)?;
    if let Some(choice) = definition.resolution_object_choice.as_ref() {
        if choice.minimum > choice.maximum || choice.maximum > plan.count {
            return None;
        }
        plan.count = choice.maximum;
        plan.minimum = choice.minimum;
        plan.reveal = choice.reveal;
        plan.decision_player =
            super::trigger_reference::resolution_trigger_player(engine, ability, choice.chooser)?;
    }
    let mut candidates = engine.objects_in(plan.source).to_vec();
    if let Some(choice) = definition.resolution_object_choice.as_ref() {
        candidates.retain(|object| {
            super::query_transmute::matches(
                engine,
                &choice.predicate,
                ability.controller,
                &ability.source,
                &TargetRef::Object(*object),
            )
        });
    }
    super::library_search_act::restrict(engine, plan.decision_player, &mut candidates);
    sort_inspected_candidates(engine, &mut candidates);
    Some((plan, candidates))
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
) -> Option<MagicOutcome> {
    let definition = engine.pack.catalog().ability(ability.definition)?;
    if definition
        .traits
        .contains(&vizier_content_magic::AbilityTrait::OptionalResolution)
    {
        return None;
    }
    begin_accepted(engine, meta, stack_object, ability, None)
}

/// Acceptance precedes inspection; declining never opens or shuffles the region.
pub(super) fn begin_accepted(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    continued: Option<&super::in_flight::InFlightAction>,
) -> Option<MagicOutcome> {
    let (plan, candidates) = ability_choice(engine.rules_query(), ability)?;
    Some(if candidates.is_empty() {
        engine.resolve_stack_ability_library_search_outcome(meta, stack_object, Vec::new())
    } else {
        if let Some(continued) = continued {
            engine.in_flight = Some(continued.clone());
        }
        engine.suspend_resolution_for_object_choice(
            meta,
            stack_object,
            plan.decision_player,
            candidates,
        )
    })
}

fn remaining(
    plan: SearchPlan,
    candidates: &[ObjectId],
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    vizier_engine::search_selection::remaining(candidates, chosen, usize::from(plan.count))
}

pub(super) fn current_choice_can_finish(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> bool {
    let query = engine.rules_query();
    let Some((plan, candidates)) = query
        .stack_spell(stack_object)
        .and_then(|spell| choice(query, stack_object, spell))
        .or_else(|| {
            let ability = query.resolution_ability(stack_object)?;
            ability_choice(query, &ability)
        })
    else {
        return false;
    };
    let minimum = usize::from(plan.minimum).min(candidates.len());
    chosen.len() >= minimum && remaining(plan, &candidates, chosen).is_some()
}

pub(super) fn current_choice<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let engine = engine.into();
    let (plan, candidates) = if let Some(spell) = engine.stack_spell(stack_object) {
        choice(engine, stack_object, spell)?
    } else {
        let ability = engine.resolution_ability(stack_object)?;
        ability_choice(engine, &ability)?
    };
    Some((plan.decision_player, candidates))
}

pub(super) fn current_candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    current_candidates_with_chosen(engine, stack_object, &[])
}

pub(super) fn current_candidates_with_chosen<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    let engine = engine.into();
    let (plan, candidates) = if let Some(spell) = engine.stack_spell(stack_object) {
        choice(engine, stack_object, spell)?
    } else {
        let ability = engine.resolution_ability(stack_object)?;
        ability_choice(engine, &ability)?
    };
    remaining(plan, &candidates, chosen)
}

pub(super) fn plan_ability_search(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
    action: &CoreActionEffect,
    chosen: &[ObjectReference],
) -> Result<AbilitySearchPlan, EngineFault> {
    let searched;
    let searcher;
    let (source, destination, count) = match action {
        CoreActionEffect::SearchRegion {
            library_owner,
            source,
            destination,
            count,
            decision_player,
        } => {
            searcher = *decision_player;
            searched = (decision_player == library_owner)
                .then(|| super::library_search_act::performed(engine, *library_owner))
                .flatten();
            if *source != engine.location(ZoneKind::Library, Some(*library_owner)) {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            (*source, *destination, *count)
        }
        _ => return Err(EngineFault::InvalidResolutionEffect),
    };
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let choice = definition.resolution_object_choice.as_ref();
    let mut candidates = engine.objects_in(source).to_vec();
    if let Some(choice) = choice {
        candidates.retain(|object| {
            super::query_transmute::matches(
                engine,
                &choice.predicate,
                ability.controller,
                &ability.source,
                &TargetRef::Object(*object),
            )
        });
    }
    let searcher = choice.map_or(Some(searcher), |choice| {
        super::trigger_reference::resolution_trigger_player(engine, ability, choice.chooser)
    });
    let searcher = searcher.ok_or(EngineFault::InvalidResolutionEffect)?;
    super::library_search_act::restrict(engine, searcher, &mut candidates);
    sort_inspected_candidates(engine, &mut candidates);
    let minimum = choice.map_or(count, |choice| choice.minimum);
    let maximum = choice.map_or(count, |choice| choice.maximum);
    let minimum = usize::from(minimum).min(candidates.len());
    let maximum = usize::from(maximum).min(candidates.len());
    if chosen.len() < minimum || chosen.len() > maximum {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let mut requests = Vec::with_capacity(chosen.len());
    for reference in chosen {
        let ObjectReference::Live(object) = reference else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        if !candidates.contains(object)
            || requests
                .iter()
                .any(|request: &ZoneChangeRequest| request.object == *object)
        {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        // Use the same destination-aware Magic hook as spell searches: a
        // battlefield destination needs a permanent, controller and entry state.
        requests.push(
            super::zone_move::plan(
                engine,
                &TargetRef::Object(*object),
                destination,
                ability.controller,
            )?
            .ok_or(EngineFault::InvalidResolutionEffect)?,
        );
    }
    let mut after = if choice.is_some_and(|choice| choice.reveal) && !requests.is_empty() {
        let movements = requests
            .iter()
            .map(|request| {
                request
                    .object
                    .generation
                    .checked_add(1)
                    .map(|generation| {
                        (
                            request,
                            ObjectId::from_parts(request.object.slot, generation),
                        )
                    })
                    .ok_or(EngineFault::Arena)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut reveals = super::knowledge::moved_objects_mutations(
            engine,
            &RulesSource::Rule(RuleTag(701_019)),
            &engine.participating_players(),
            &movements,
        )?;
        for event in &mut reveals {
            super::knowledge::record_observation(
                event,
                ability.controller,
                crate::state::CardObservation::Revealed,
            );
        }
        reveals
    } else {
        Vec::new()
    };
    after.extend(searched);
    Ok(AbilitySearchPlan { requests, after })
}

// A search does not publish library order. Definition order is stable across
// shuffled hypotheses; object identity breaks ties only between cards whose
// permitted faces are indistinguishable to this chooser.
pub(in crate::game) fn sort_inspected_candidates(
    engine: RulesQuery<'_>,
    candidates: &mut [ObjectId],
) {
    vizier_engine::search_selection::order(candidates, |object| engine.card_definition(*object));
}

pub(super) fn finish_ability_suspended_with_cursor(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    chosen: ObjectId,
    previously_chosen: &[ObjectId],
    in_flight: &mut super::in_flight::InFlightAction,
) -> MagicOutcome {
    if in_flight.address != engine.state.active_flow_address() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let Some(ability) = engine
        .rules_query()
        .resolution_ability(stack_object)
        .map(std::borrow::Cow::into_owned)
    else {
        return faulted(EngineFault::StackObject);
    };
    let Some((plan, candidates)) = ability_choice(engine.rules_query(), &ability) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Some(remaining_candidates) = remaining(plan, &candidates, previously_chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !remaining_candidates.contains(&chosen) {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let mut selected = previously_chosen.to_vec();
    selected.push(chosen);
    let Some(next_candidates) = remaining(plan, &candidates, &selected) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !next_candidates.is_empty() {
        if let Err(error) = in_flight.continue_ability_object_choice(
            stack_object,
            plan.decision_player,
            next_candidates.clone(),
            selected,
        ) {
            return faulted(error);
        }
        return MagicOutcome::SuspendedObjectChoice(super::PendingObjectChoiceDecision {
            id: in_flight.decision,
            player: plan.decision_player,
            authority: engine
                .decision_authority(plan.decision_player)
                .expect("validated library-search decision player"),
            source: stack_object,
            expected_revision: in_flight.decision_revision,
            candidates: next_candidates,
        });
    }
    engine.resolve_stack_ability_library_search_outcome(meta, stack_object, selected)
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &SpellState,
) -> MagicOutcome {
    let Some((plan, candidates)) = choice(engine.rules_query(), spell_object, spell) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if candidates.is_empty() {
        finish(engine, meta, spell_object, spell, &[])
    } else {
        engine.suspend_spell_resolution_for_object_choice(
            meta,
            spell_object,
            plan.decision_player,
            candidates,
        )
    }
}

#[cfg(test)]
pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    chosen: ObjectId,
) -> MagicOutcome {
    let Some(spell) = engine.rules_query().stack_spell(spell_object).cloned() else {
        return faulted(EngineFault::StackObject);
    };
    finish(engine, meta, spell_object, &spell, &[chosen])
}

pub(super) fn finish_suspended_with_cursor(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    chosen: ObjectId,
    previously_chosen: &[ObjectId],
    in_flight: &mut super::in_flight::InFlightAction,
) -> MagicOutcome {
    let Some(spell) = engine.rules_query().stack_spell(spell_object).cloned() else {
        return faulted(EngineFault::StackObject);
    };
    if in_flight.address != engine.state.active_flow_address() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let Some((plan, candidates)) = choice(engine.rules_query(), spell_object, &spell) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Some(remaining_candidates) = remaining(plan, &candidates, previously_chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !remaining_candidates.contains(&chosen) {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let mut selected = previously_chosen.to_vec();
    selected.push(chosen);
    let Some(next_candidates) = remaining(plan, &candidates, &selected) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !next_candidates.is_empty() {
        if let Err(error) = in_flight.continue_spell_resolution_object_choice(
            spell_object,
            plan.decision_player,
            next_candidates.clone(),
            selected,
        ) {
            return faulted(error);
        }
        return MagicOutcome::SuspendedObjectChoice(super::PendingObjectChoiceDecision {
            id: in_flight.decision,
            player: plan.decision_player,
            authority: engine
                .decision_authority(plan.decision_player)
                .expect("validated library-search decision player"),
            source: spell_object,
            expected_revision: in_flight.decision_revision,
            candidates: next_candidates,
        });
    }
    finish(engine, meta, spell_object, &spell, &selected)
}

pub(super) fn finish_declined(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> MagicOutcome {
    if engine
        .rules_query()
        .resolution_ability(stack_object)
        .is_some()
    {
        return engine.resolve_stack_ability_library_search_outcome(
            meta,
            stack_object,
            chosen.to_vec(),
        );
    }
    let Some(spell) = engine.rules_query().stack_spell(stack_object).cloned() else {
        return faulted(EngineFault::StackObject);
    };
    finish(engine, meta, stack_object, &spell, chosen)
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &SpellState,
    chosen: &[ObjectId],
) -> MagicOutcome {
    let Some((plan, candidates)) = choice(engine.rules_query(), spell_object, spell) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let minimum = usize::from(plan.minimum).min(candidates.len());
    let maximum = usize::from(plan.count).min(candidates.len());
    if chosen.len() < minimum
        || chosen.len() > maximum
        || chosen
            .iter()
            .enumerate()
            .any(|(index, object)| !candidates.contains(object) || chosen[..index].contains(object))
    {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let before_zone_change_batches = if chosen.is_empty() {
        Vec::new()
    } else {
        // The destination decides the role a found card takes, so battlefield
        // searches enter as permanents while the rest stay zone cards.
        let mut requests = Vec::with_capacity(chosen.len());
        for object in chosen.iter().copied() {
            match super::zone_move::plan(
                engine.rules_query(),
                &TargetRef::Object(object),
                plan.destination,
                plan.decision_player,
            ) {
                Ok(Some(request)) => requests.push(request),
                Ok(None) => return faulted(EngineFault::ProgramEvaluation),
                Err(error) => return faulted(error),
            }
        }
        vec![requests]
    };
    let mut after = Vec::new();
    if plan.reveal && !chosen.is_empty() {
        let requests = &before_zone_change_batches[0];
        let mut movements = Vec::with_capacity(requests.len());
        for request in requests {
            let Some(successor) = request
                .object
                .generation
                .checked_add(1)
                .map(|generation| ObjectId::from_parts(request.object.slot, generation))
            else {
                return faulted(EngineFault::Arena);
            };
            movements.push((request, successor));
        }
        // The spell leaves the stack before these post-move grants are
        // applied, so their lifetime source must not be a now-departed live
        // spell object.
        let source = crate::state::RulesSource::Rule(crate::state::RuleTag(701_019));
        let viewers = engine.participating_players();
        match super::knowledge::moved_objects_mutations(
            engine.rules_query(),
            &source,
            &viewers,
            &movements,
        ) {
            Ok(mut events) => {
                for event in &mut events {
                    super::knowledge::record_observation(
                        event,
                        plan.decision_player,
                        crate::state::CardObservation::Revealed,
                    );
                }
                after.extend(events);
            }
            Err(error) => return faulted(error),
        }
    }
    if plan.decision_player == plan.shuffle_player {
        after.extend(super::library_search_act::performed(
            engine.rules_query(),
            plan.shuffle_player,
        ));
    }
    let mut before = vec![start_resolving(engine, spell_object)];
    if let Some((
        _,
        _,
        Some(ProgramEffect::ScheduleProgram {
            second,
            ability,
            boundary,
            captures,
        }),
    )) = current_plan(engine.rules_query(), spell_object, spell)
    {
        let Some(effect_id) = engine
            .state
            .effects()
            .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .ok()
            .and_then(|mut ids| ids.pop())
        else {
            return faulted(EngineFault::EffectIdentity);
        };
        let event = match super::schedule::program_event(
            engine.rules_query(),
            effect_id,
            super::schedule::ScheduledProgramContext {
                source: ObjectReference::Live(spell_object),
                controller: spell.controller,
                provenance_program: spell.program,
            },
            super::schedule::Payload {
                creator: ability,
                second,
            },
            boundary,
            &captures,
        ) {
            Ok(event) => event,
            Err(error) => return faulted(error),
        };
        before.push(event);
    }
    engine.finish_instant(
        meta,
        spell_object,
        InstantResolutionEffects {
            mutations: before,
            before_zone_change_batches,
            library_edits: vec![crate::state::LibraryEdit::shuffle(plan.shuffle_player)],
            after,
            ..InstantResolutionEffects::default()
        },
    )
}
