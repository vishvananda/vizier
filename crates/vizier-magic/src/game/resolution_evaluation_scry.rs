//! A scry request observes the library after preceding evaluated draws.

use vizier_core::{ObjectId, PlayerId};

use crate::game::command::BoundaryPlan;
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, EvaluationRequest, MagicEventKind, PerformedKeywordAction, ProgramEvaluation,
    RegionReorderEvent, ScryInstruction, ZoneKind,
};

use super::{Step, stage_prepared};

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().and_then(instruction).is_some()
}

pub(in crate::game) fn valid_cursor(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    instruction(cursor).is_some_and(|request| validate(engine, cursor, request).is_ok())
}

fn instruction(cursor: &InFlightAction) -> Option<&ScryInstruction> {
    match cursor.evaluation.as_ref()?.requests.front()? {
        EvaluationRequest::Scry(request) => Some(request),
        _ => None,
    }
}

fn top(engine: &MagicEngine, request: &ScryInstruction) -> Result<Vec<ObjectId>, EngineFault> {
    if request.count <= 0 || !engine.active_game().players.contains_key(&request.player) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(engine
        .objects_in(engine.location(ZoneKind::Library, Some(request.player)))
        .iter()
        .rev()
        .take(usize::try_from(request.count).unwrap_or(usize::MAX))
        .copied()
        .collect())
}

/// A current evaluated top-library decision discloses only its pinned window.
/// Keep this transient permission outside committed knowledge; earlier bottom
/// selections remain visible until their shared reorder commits.
pub(in crate::game) fn visible_library_objects(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    if let Some(window) =
        crate::game::resolution_evaluation_revealed_creature::visible_library_objects(
            engine, viewer,
        )
    {
        return Some(window);
    }
    if let Some(window) = super::entry_recorded::visible_library_objects(engine, viewer) {
        return Some(window);
    }
    let cursor = engine.in_flight.as_ref()?;
    if !matches!(cursor.stage, InFlightStage::ObjectGroupChoice { .. })
        || engine.decision_authority(cursor.decision_player) != Some(viewer)
        || engine.validate_in_flight().is_err()
    {
        return None;
    }
    let request = instruction(cursor)?;
    if request.player != cursor.decision_player {
        return None;
    }
    let objects = top(engine, request).ok()?;
    Some((request.player, objects))
}

pub(super) fn retain_first_answer(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    prior: &[crate::game::in_flight::ObjectGroupSelection],
) -> Result<(), EngineFault> {
    if prior.is_empty() {
        return Ok(());
    }
    let [selection] = prior else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let Some(EvaluationRequest::Scry(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let expected = choice(engine, object, request)?;
    let distinct = selection
        .objects
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    if selection.choice != expected
        || selection.objects.len() != distinct.len()
        || selection
            .objects
            .iter()
            .any(|card| !expected.candidates.contains(card))
        || expected
            .candidates
            .len()
            .saturating_sub(selection.objects.len())
            <= 1
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    // This is the production branch that retains the answer and returns no
    // mutation plan. Do not apply a reorder or replay the earlier draw.
    let _uncommitted = apply_answer(engine, evaluation, &selection.objects)?;
    Ok(())
}

fn choice(
    engine: &MagicEngine,
    object: ObjectId,
    request: &ScryInstruction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    let mut candidates = top(engine, request)?;
    let minimum = if let Some(bottom) = &request.bottom {
        if bottom.iter().any(|card| !candidates.contains(card))
            || bottom
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != bottom.len()
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        candidates.retain(|card| !bottom.contains(card));
        u32::try_from(candidates.len()).map_err(|_| EngineFault::InvalidInFlightCursor)?
    } else {
        0
    };
    let maximum =
        u32::try_from(candidates.len()).map_err(|_| EngineFault::InvalidInFlightCursor)?;
    Ok(ObjectGroupChoiceSpec {
        source: Some(object),
        kind: ObjectGroupChoiceKind::LibrarySelection,
        minimum,
        maximum,
        ordered: true,
        candidates,
    })
}

pub(in crate::game) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let cursor = engine.in_flight.as_ref()?;
    (cursor.subject.object() == object).then_some(())?;
    let request = instruction(cursor)?;
    Some((request.player, choice(engine, object, request).ok()?))
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &ScryInstruction,
) -> Result<(), EngineFault> {
    let expected = choice(engine, cursor.subject.object(), request)?;
    super::top_destination::destination(
        engine,
        cursor
            .evaluation
            .as_ref()
            .ok_or(EngineFault::InvalidInFlightCursor)?,
        request,
    )?;
    if cursor.decision_player != request.player
        || expected.candidates.is_empty()
        || !super::object_group::matches_stage(&cursor.stage, &expected)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &ScryInstruction,
) -> Result<Step, EngineFault> {
    let choice = choice(view, object, request)?;
    let destination = super::top_destination::destination(view, evaluation, request)?;
    let mut plan = super::resolution_prefix(view, object);
    if choice.candidates.is_empty() {
        if destination.is_none() {
            // The count is positive, so the player scried (CR 701.22d).
            plan.after.push(scried(view, request.player, 0));
        } else {
            plan.after
                .push(super::super::library_top_reorder::surveil_receipt(
                    view.rules_query(),
                    request.player,
                    u64::try_from(request.count).map_err(|_| EngineFault::InvalidInFlightCursor)?,
                    0,
                ));
        }
        evaluation.requests.pop_front();
    }
    let decision = (!choice.candidates.is_empty()).then_some((
        request.player,
        InFlightStage::ObjectGroupChoice {
            source: choice.source,
            kind: choice.kind,
            minimum: choice.minimum,
            maximum: choice.maximum,
            ordered: choice.ordered,
            candidates: choice.candidates,
        },
    ));
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn apply_answer(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let Some(EvaluationRequest::Scry(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let request = request.clone();
    let destination = super::top_destination::destination(engine, evaluation, &request)?;
    let inspected = top(engine, &request)?;
    if selected.iter().any(|card| !inspected.contains(card)) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let (bottom, ordered_top) = if let Some(bottom) = &request.bottom {
        let remaining = inspected
            .iter()
            .copied()
            .filter(|card| !bottom.contains(card))
            .collect::<Vec<_>>();
        if selected.len() != remaining.len()
            || selected.iter().any(|card| !remaining.contains(card))
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        (bottom.clone(), selected.to_vec())
    } else {
        let remaining = inspected
            .iter()
            .copied()
            .filter(|card| !selected.contains(card))
            .collect::<Vec<_>>();
        if remaining.len() > 1 {
            let Some(EvaluationRequest::Scry(request)) = evaluation.requests.front_mut() else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            request.bottom = Some(selected.to_vec());
            return Ok(BoundaryPlan::default());
        }
        (selected.to_vec(), remaining)
    };
    let region_id = engine
        .location(ZoneKind::Library, Some(request.player))
        .region;
    let region = engine
        .active_game()
        .regions
        .get(region_id)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let before = region.loose_objects.clone();
    if before
        .iter()
        .rev()
        .take(inspected.len())
        .copied()
        .collect::<Vec<_>>()
        != inspected
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    if let Some(destination) = destination {
        let source = evaluation_source(engine)?;
        let plan = super::super::library_top_reorder::surveil_plan(
            engine.rules_query(),
            source,
            request.player,
            destination,
            super::super::library_top_reorder::SurveilSelection {
                requested: u64::try_from(request.count)
                    .map_err(|_| EngineFault::InvalidInFlightCursor)?,
                top: &inspected,
                moved: &bottom,
                ordered: &ordered_top,
            },
        )?;
        evaluation.requests.pop_front();
        return Ok(plan);
    }
    let bottomed = u64::try_from(bottom.len()).unwrap_or(u64::MAX);
    let mut after = bottom;
    after.extend_from_slice(&before[..before.len() - inspected.len()]);
    after.extend(ordered_top.iter().rev().copied());
    let after_identity_epoch = region
        .identity_epoch
        .checked_add(1)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let scried = scried(engine, request.player, inspected.len());
    evaluation.requests.pop_front();
    let mut performed = vec![scried];
    if bottomed > 0 {
        performed.push(MagicEventKind::KeywordActionPerformed {
            game: engine.state.active_game_id(),
            player: request.player,
            action: PerformedKeywordAction::BottomWhileScry,
            amount: bottomed,
            object: None,
            other: None,
        });
    }
    Ok(BoundaryPlan {
        after: performed,
        before: vec![MagicEventKind::RegionReordered(RegionReorderEvent {
            game: engine.state.active_game_id(),
            region: region_id,
            before: before.to_vec(),
            after,
            affected: inspected,
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch,
        })],
        ..BoundaryPlan::default()
    })
}

fn scried(engine: &MagicEngine, player: PlayerId, looked: usize) -> MagicEventKind {
    MagicEventKind::KeywordActionPerformed {
        game: engine.state.active_game_id(),
        player,
        action: PerformedKeywordAction::Scry,
        amount: u64::try_from(looked).unwrap_or(u64::MAX),
        object: None,
        other: None,
    }
}

fn evaluation_source(engine: &MagicEngine) -> Result<ObjectId, EngineFault> {
    engine
        .in_flight
        .as_ref()
        .map(|cursor| cursor.subject.object())
        .ok_or(EngineFault::InvalidInFlightCursor)
}
