//! Multiple private selections share hideaway's adapter and the engine partitioner.
use super::{Choice, ChoiceMode, continue_choice, current_candidates};
use crate::game::command::faulted;
use crate::game::in_flight::InFlightAction;
use crate::game::resolve::{InstantResolutionEffects, start_resolving};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{MagicEventKind, ObjectReference, RegionReorderEvent};
use vizier_core::ObjectId;
use vizier_engine::region_inspection_many::choose_many_and_bury;

pub(super) fn answer(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    choice: &Choice,
    selected: Option<ObjectId>,
    chosen: &[ObjectId],
    in_flight: &mut InFlightAction,
) -> MagicOutcome {
    let take = match choice.mode {
        ChoiceMode::Cloak { take } => take,
        ChoiceMode::CloakHand => 1,
        _ => return faulted(EngineFault::InvalidInFlightCursor),
    };
    let Some(candidates) = current_candidates(engine.rules_query(), stack, chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(selected) = selected.filter(|object| candidates.contains(object)) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let mut chosen = chosen.to_vec();
    chosen.push(selected);
    if chosen.len() == usize::from(take).min(choice.top.len()) {
        return finish(engine, meta, stack, choice, &chosen);
    }
    let Some(candidates) = current_candidates(engine.rules_query(), stack, &chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    continue_choice(
        engine,
        stack,
        choice.controller,
        candidates,
        chosen,
        in_flight,
    )
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    choice: &Choice,
    selected: &[ObjectId],
) -> MagicOutcome {
    let planned = if matches!(choice.mode, ChoiceMode::CloakHand) {
        plan_hand(engine, stack, choice, selected)
    } else {
        plan(engine, stack, choice, selected)
    };
    match planned {
        Ok(effects) => {
            crate::game::library_top_exile::finish_resolution_instant(meta, stack, engine, effects)
        }
        Err(error) => faulted(error),
    }
}

fn plan(
    engine: &MagicEngine,
    stack: ObjectId,
    choice: &Choice,
    selected: &[ObjectId],
) -> Result<InstantResolutionEffects, EngineFault> {
    let ChoiceMode::Cloak { take } = choice.mode else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let query = engine.rules_query();
    let region = engine
        .active_game()
        .regions
        .get(choice.region)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let mut adapter = super::hideaway::Partition {
        engine,
        order: &region.loose_objects,
        random: None,
        region: choice.region,
    };
    let partition =
        choose_many_and_bury(&mut adapter, choice.top.len(), usize::from(take), selected)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    if partition
        .inspected
        .iter()
        .rev()
        .copied()
        .collect::<Vec<_>>()
        != choice.top
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut effects = InstantResolutionEffects::default();
    effects.mutations.push(start_resolving(engine, stack));
    super::record_inspection(query, stack, choice, &mut effects.mutations)?;
    if let Some(event) = adapter.random {
        effects.mutations.push(event);
    }
    let references = selected
        .iter()
        .copied()
        .map(ObjectReference::Live)
        .collect::<Vec<_>>();
    crate::game::manifest::plan_cards_with_profile(
        query,
        &references,
        choice.controller,
        crate::game::cloak::CLOAK_FACE_DOWN,
        &mut effects.mutations,
        &mut effects.requests,
    )?;
    let before = region
        .loose_objects
        .iter()
        .copied()
        .filter(|card| !selected.contains(card))
        .collect::<Vec<_>>();
    if partition.remaining != before {
        effects
            .after
            .push(MagicEventKind::RegionReordered(RegionReorderEvent {
                game: query.address().game,
                region: choice.region,
                before,
                after: partition.remaining,
                affected: choice
                    .top
                    .iter()
                    .copied()
                    .filter(|card| !selected.contains(card))
                    .collect(),
                before_identity_epoch: region.identity_epoch,
                after_identity_epoch: region
                    .identity_epoch
                    .checked_add(1)
                    .ok_or(EngineFault::ProgramEvaluation)?,
            }));
    }
    Ok(effects)
}

fn plan_hand(
    engine: &MagicEngine,
    stack: ObjectId,
    choice: &Choice,
    selected: &[ObjectId],
) -> Result<InstantResolutionEffects, EngineFault> {
    if selected.len() != usize::from(!choice.top.is_empty())
        || selected.iter().any(|id| !choice.top.contains(id))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut effects = InstantResolutionEffects::default();
    effects.mutations.push(start_resolving(engine, stack));
    let references = selected
        .iter()
        .copied()
        .map(ObjectReference::Live)
        .collect::<Vec<_>>();
    crate::game::manifest::plan_cards_with_profile(
        engine.rules_query(),
        &references,
        choice.controller,
        crate::game::cloak::CLOAK_FACE_DOWN,
        &mut effects.mutations,
        &mut effects.requests,
    )?;
    Ok(effects)
}
