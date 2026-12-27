use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::in_flight::InFlightAction;
use super::query::{AbilityTargetQueries, RulesQuery};
use super::resolve::{InstantResolutionEffects, start_resolving};
use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingObjectChoiceDecision,
};
use crate::state::{ObjectReference, TargetRef, ZoneKind};

struct Choice {
    player: PlayerId,
    objects: Vec<ObjectId>,
    destination: crate::state::ObjectLocation,
    count: usize,
}

pub(super) fn handles(effects: &[ProgramEffect]) -> bool {
    matches!(
        effects,
        [ProgramEffect::CoreAction(
            CoreActionEffect::MoveTargetsToRegionInChosenOrder { .. }
                | CoreActionEffect::OrderRegionCardsIntoRegion { .. }
        )]
    )
}

fn choice(engine: RulesQuery<'_>, stack_object: ObjectId) -> Option<Choice> {
    let spell = engine.stack_spell(stack_object)?;
    let ability = engine.spell_ability(stack_object)?;
    let (program, verification) = engine.pack.verified_program(spell.program)?;
    let parameters =
        super::resolve::spell_program_inputs(program, ability, &spell.choices, spell.controller)?;
    let effects = super::evaluator::evaluate_verified(
        &AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query: engine,
            ability: ability.id,
            groups: &ability.targets,
            choices: &spell.choices,
            source_controller: spell.controller,
            source: ObjectReference::Live(stack_object),
            variables: Some(&spell.choices.variables),
            settled: None,
        },
        engine.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .ok()?;
    if let [
        ProgramEffect::CoreAction(CoreActionEffect::MoveTargetsToRegionInChosenOrder {
            player,
            targets,
            destination,
        }),
    ] = effects.as_slice()
    {
        let objects = targets
            .iter()
            .map(|target| match target {
                TargetRef::Object(object) => engine.object(*object).map(|_| *object),
                TargetRef::Player(_) | TargetRef::Team(_) => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let all_distinct = objects
            .iter()
            .enumerate()
            .all(|(index, object)| !objects[..index].contains(object));
        return all_distinct.then_some(Choice {
            player: *player,
            count: objects.len(),
            objects,
            destination: *destination,
        });
    }
    let [
        ProgramEffect::CoreAction(CoreActionEffect::OrderRegionCardsIntoRegion {
            player,
            source,
            destination,
            count,
        }),
    ] = effects.as_slice()
    else {
        return None;
    };
    if *source != engine.location(ZoneKind::Hand, Some(*player))
        || *destination != engine.location(ZoneKind::Library, Some(*player))
    {
        return None;
    }
    let objects = engine.objects_in(*source).to_vec();
    Some(Choice {
        player: *player,
        count: usize::from(*count).min(objects.len()),
        objects,
        destination: *destination,
    })
}

fn remaining(choice: &Choice, chosen: &[ObjectId]) -> Option<Vec<ObjectId>> {
    if chosen.len() > choice.count
        || chosen.iter().any(|object| !choice.objects.contains(object))
        || chosen
            .iter()
            .enumerate()
            .any(|(index, object)| chosen[..index].contains(object))
    {
        return None;
    }
    if chosen.len() == choice.count {
        return Some(Vec::new());
    }
    Some(
        choice
            .objects
            .iter()
            .copied()
            .filter(|object| !chosen.contains(object))
            .collect(),
    )
}

pub(super) fn current_candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    let choice = choice(engine.into(), stack_object)?;
    let remaining = remaining(&choice, chosen)?;
    (!remaining.is_empty()).then_some(remaining)
}

pub(super) fn decision_player<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<PlayerId> {
    Some(choice(engine.into(), stack_object)?.player)
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
) -> MagicOutcome {
    let Some(choice) = choice(engine.rules_query(), stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if choice.objects.is_empty() {
        return finish(engine, meta, stack_object, &choice, &[]);
    }
    if !engine.players().contains(&choice.player) {
        return faulted(EngineFault::ProgramEvaluation);
    }
    engine.suspend_spell_resolution_for_object_choice(
        meta,
        stack_object,
        choice.player,
        choice.objects,
    )
}

pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: ObjectId,
    chosen: &[ObjectId],
    in_flight: &mut InFlightAction,
) -> MagicOutcome {
    if in_flight.address != engine.state.active_flow_address() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let Some(choice) = choice(engine.rules_query(), stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Some(candidates) = remaining(&choice, chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !candidates.contains(&selected) {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let mut ordered = chosen.to_vec();
    ordered.push(selected);
    let Some(remaining) = remaining(&choice, &ordered) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if remaining.is_empty() {
        return finish(engine, meta, stack_object, &choice, &ordered);
    }
    if let Err(error) = in_flight.continue_spell_resolution_object_choice(
        stack_object,
        choice.player,
        remaining.clone(),
        ordered,
    ) {
        return faulted(error);
    }
    MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
        id: in_flight.decision,
        player: choice.player,
        authority: super::controlled_play::resolving_spell_authority(
            engine.rules_query(),
            choice.player,
            stack_object,
        )
        .or_else(|| engine.decision_authority(choice.player))
        .expect("validated ordered-zone-move decision player"),
        source: stack_object,
        expected_revision: in_flight.decision_revision,
        candidates: remaining,
    })
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    ordered: &[ObjectId],
) -> MagicOutcome {
    if ordered.len() != choice.count
        || ordered
            .iter()
            .any(|object| !choice.objects.contains(object))
        || ordered
            .iter()
            .enumerate()
            .any(|(index, object)| ordered[..index].contains(object))
    {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let requests = ordered
        .iter()
        .rev()
        .map(|object| {
            super::zone_move::plan(
                engine.rules_query(),
                &TargetRef::Object(*object),
                choice.destination,
                choice.player,
            )
        })
        .collect::<Result<Vec<_>, _>>();
    let requests = match requests {
        Ok(requests) => requests
            .into_iter()
            .flatten()
            .map(|request| {
                if engine
                    .active_game()
                    .regions
                    .get(choice.destination.region)
                    .is_some_and(|region| region.kind == ZoneKind::Library)
                {
                    request.with_library_placement(crate::state::LibraryPlacementEvidence {
                        edge: crate::state::LibraryEdge::Top,
                        order: crate::state::LibraryPlacementOrder::ChosenBy(choice.player),
                    })
                } else {
                    request
                }
            })
            .collect::<Vec<_>>(),
        Err(error) => return faulted(error),
    };
    engine.finish_instant(
        meta,
        stack_object,
        InstantResolutionEffects {
            mutations: vec![start_resolving(engine, stack_object)],
            before_zone_change_batches: (!requests.is_empty())
                .then_some(requests)
                .into_iter()
                .collect(),
            ..InstantResolutionEffects::default()
        },
    )
}
