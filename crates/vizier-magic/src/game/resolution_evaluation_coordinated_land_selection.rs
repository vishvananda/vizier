//! Resumable per-player creature-tap and land-selection choices.

use std::collections::BTreeSet;

use vizier_content_magic::{BasicLandType, ManaColor, PermanentType};
use vizier_core::{ObjectId, PlayerId};

use super::super::command::BoundaryPlan;
use super::super::evaluator::DestroySelection;
use super::super::in_flight::{
    InFlightAction, InFlightStage, ObjectGroupChoiceSpec, ObjectGroupSelection,
};
use super::super::query::RulesQuery;
use super::super::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, CoordinatedLandSelectionInstruction, CoordinatedLandSelectionPhase,
    CoordinatedLandSelectionTappedCreature, EvaluationRequest, ObjectReference, ObjectRole,
    ProgramEvaluation, ZoneKind,
};

#[path = "resolution_coordinated_tap_receipt.rs"]
pub(in crate::game) mod receipts;

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .and_then(|evaluation| evaluation.requests.front())
        .is_some_and(|request| matches!(request, EvaluationRequest::CoordinatedLandSelection(_)))
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    _context: &super::context::Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    mut request: CoordinatedLandSelectionInstruction,
) -> Result<super::Step, EngineFault> {
    let land = named_land_type(view, object)?;
    validate_land_selection(view, &request, land)?;
    if let Some((player, choice)) = next_tap_choice(view.rules_query(), &mut request)? {
        set_request(evaluation, request)?;
        return choice_step(view, object, cause, player, choice);
    }
    if request.tapped.is_empty() {
        return finish(view, object, cause, evaluation, &request, land);
    }
    if !receipts::applied(view, object, &request.tapped)? {
        let (state, initial, events) = receipts::tap(view, object, cause, &request.tapped)?;
        let decision =
            next_land_choice(view.query_environment().query(&state), &mut request, land)?;
        set_request(evaluation, request)?;
        return Ok(super::Step {
            state,
            initial,
            events,
            decision: decision.map(|(player, choice)| (player, group_stage(choice))),
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    if let Some((player, choice)) = next_land_choice(view.rules_query(), &mut request, land)? {
        set_request(evaluation, request)?;
        choice_step(view, object, cause, player, choice)
    } else {
        finish(view, object, cause, evaluation, &request, land)
    }
}

/// Collect all tap choices in APNAP order before applying their simultaneous tap batch.
pub(super) fn next_tap_choice(
    query: RulesQuery<'_>,
    request: &mut CoordinatedLandSelectionInstruction,
) -> Result<Option<(PlayerId, ObjectGroupChoiceSpec)>, EngineFault> {
    while let CoordinatedLandSelectionPhase::Tap { player } = request.phase {
        let index = usize::try_from(player).map_err(|_| EngineFault::ProgramEvaluation)?;
        let Some(&player_id) = request.players.get(index) else {
            if let Some(tapped) = request.tapped.first() {
                request.phase = land_phase(request, tapped.player, 0)?;
            }
            return Ok(None);
        };
        let candidates = tap_candidates(query, player_id, &request.tapped);
        if !candidates.is_empty() {
            return Ok(Some((player_id, group(candidates, usize::MAX)?)));
        }
        request.phase = CoordinatedLandSelectionPhase::Tap {
            player: next_index(player)?,
        };
    }
    Ok(None)
}

pub(super) fn next_land_choice(
    query: RulesQuery<'_>,
    request: &mut CoordinatedLandSelectionInstruction,
    land: BasicLandType,
) -> Result<Option<(PlayerId, ObjectGroupChoiceSpec)>, EngineFault> {
    let CoordinatedLandSelectionPhase::ChoosePlains { creature, .. } = request.phase else {
        return Ok(None);
    };
    let Some(tapped) = request.tapped.get(creature as usize) else {
        return Ok(None);
    };
    let candidates = land_candidates(query, land);
    if candidates.is_empty() {
        return Ok(None);
    }
    request.phase = land_phase(request, tapped.player, creature)?;
    Ok(Some((
        tapped.player,
        group(candidates, plains_limit(request, creature, tapped.player))?,
    )))
}

fn land_phase(
    request: &CoordinatedLandSelectionInstruction,
    player: PlayerId,
    creature: u32,
) -> Result<CoordinatedLandSelectionPhase, EngineFault> {
    let player = request
        .players
        .iter()
        .position(|candidate| *candidate == player)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    Ok(CoordinatedLandSelectionPhase::ChoosePlains {
        player: bounded_count(player)?,
        creature,
    })
}

pub(super) fn validate_instruction(
    view: &MagicEngine,
    request: &CoordinatedLandSelectionInstruction,
) -> Result<(), EngineFault> {
    if !view.active_game().players.contains_key(&request.controller) || request.players.is_empty() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    if unique_tapped_count(&request.tapped) != request.tapped.len()
        || request.players.iter().collect::<BTreeSet<_>>().len() != request.players.len()
        || request
            .players
            .iter()
            .any(|player| !view.active_game().players.contains_key(player))
        || request
            .tapped
            .iter()
            .any(|tapped| !request.players.contains(&tapped.player))
        || request.chosen_plains.len() > request.tapped.len().saturating_mul(2)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    match request.phase {
        CoordinatedLandSelectionPhase::Tap { player } => {
            if usize::try_from(player).map_or(true, |index| index > request.players.len()) {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        }
        CoordinatedLandSelectionPhase::ChoosePlains { player, creature } => {
            let player_index =
                usize::try_from(player).map_err(|_| EngineFault::InvalidInFlightCursor)?;
            let creature_index =
                usize::try_from(creature).map_err(|_| EngineFault::InvalidInFlightCursor)?;
            if player_index >= request.players.len()
                || creature_index > request.tapped.len()
                || (creature_index < request.tapped.len()
                    && request.tapped[creature_index].player != request.players[player_index])
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        }
    }
    Ok(())
}

fn validate_land_selection(
    view: &MagicEngine,
    request: &CoordinatedLandSelectionInstruction,
    land: BasicLandType,
) -> Result<(), EngineFault> {
    validate_instruction(view, request)?;
    if request
        .chosen_plains
        .iter()
        .any(|object| !is_named_land(view.rules_query(), *object, land))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(in crate::game) fn validate_choice(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let Some(EvaluationRequest::CoordinatedLandSelection(request)) = cursor
        .evaluation
        .as_ref()
        .and_then(|evaluation| evaluation.requests.front())
    else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let (player, choice) = expected_choice(engine, cursor, request)?;
    if receipts::applied(engine, cursor.subject.object(), &request.tapped)?
        != matches!(
            request.phase,
            CoordinatedLandSelectionPhase::ChoosePlains { .. }
        )
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let InFlightStage::ObjectGroupChoice {
        source,
        kind,
        minimum,
        maximum,
        ordered,
        candidates,
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let offered = ObjectGroupChoiceSpec {
        source: *source,
        kind: *kind,
        minimum: *minimum,
        maximum: *maximum,
        ordered: *ordered,
        candidates: candidates.clone(),
    };
    if cursor.decision_player != player || !choice.same_selection_domain(&offered) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

fn choice_step(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    player: PlayerId,
    choice: ObjectGroupChoiceSpec,
) -> Result<super::Step, EngineFault> {
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(super::Step {
        state,
        initial,
        events,
        decision: Some((player, group_stage(choice))),
        pending: None,
        complete: false,
        work_required: None,
    })
}

fn group_stage(choice: ObjectGroupChoiceSpec) -> InFlightStage {
    InFlightStage::ObjectGroupChoice {
        source: choice.source,
        kind: choice.kind,
        minimum: choice.minimum,
        maximum: choice.maximum,
        ordered: choice.ordered,
        candidates: choice.candidates,
    }
}

fn finish(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    evaluation: &mut ProgramEvaluation,
    request: &CoordinatedLandSelectionInstruction,
    land: BasicLandType,
) -> Result<super::Step, EngineFault> {
    let prior = view
        .in_flight
        .as_ref()
        .map_or(&[][..], |cursor| cursor.object_group_selections.as_slice());
    let destruction = match destruction(view, request, prior, land)? {
        Ok(plan) => plan,
        Err((player, choice)) => {
            set_request(evaluation, request.clone())?;
            return choice_step(view, object, cause, player, choice);
        }
    };
    let mut plan = BoundaryPlan::default();
    if let Some(clear) = receipts::clear(view, object)? {
        plan.before.push(clear);
    }
    plan.before.extend(destruction.mutations);
    if !destruction.requests.is_empty() {
        plan.zone_change_batches.push(destruction.requests);
    }
    let (state, initial, events) = super::stage_prepared(view, object, cause, plan)?;
    evaluation.requests.pop_front();
    Ok(super::Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn apply_answer(
    evaluation: &mut ProgramEvaluation,
    objects: &[ObjectId],
) -> Result<(), EngineFault> {
    let Some(EvaluationRequest::CoordinatedLandSelection(request)) =
        evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if ready_to_destroy(request) {
        return (objects.len() == 1)
            .then_some(())
            .ok_or(EngineFault::InvalidInFlightChoices);
    }
    match request.phase {
        CoordinatedLandSelectionPhase::Tap { player } => {
            let player_index =
                usize::try_from(player).map_err(|_| EngineFault::InvalidInFlightCursor)?;
            let player_id = request
                .players
                .get(player_index)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            request
                .tapped
                .extend(objects.iter().copied().map(|creature| {
                    CoordinatedLandSelectionTappedCreature {
                        player: *player_id,
                        creature,
                    }
                }));
            request.phase = CoordinatedLandSelectionPhase::Tap {
                player: next_index(player)?,
            };
        }
        CoordinatedLandSelectionPhase::ChoosePlains { player, creature } => {
            request.chosen_plains.extend(objects.iter().copied());
            let affected = request
                .tapped
                .get(creature as usize)
                .ok_or(EngineFault::InvalidInFlightCursor)?
                .player;
            let creature = creature
                .checked_add(bounded_count(taps_for(request, creature, affected))?)
                .ok_or(EngineFault::ProgramEvaluation)?;
            request.phase = match request.tapped.get(creature as usize) {
                Some(tapped) => land_phase(request, tapped.player, creature)?,
                None => CoordinatedLandSelectionPhase::ChoosePlains { player, creature },
            }
        }
    }
    Ok(())
}

pub(super) fn expected_choice(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &CoordinatedLandSelectionInstruction,
) -> Result<(PlayerId, ObjectGroupChoiceSpec), EngineFault> {
    let land = named_land_type(engine, cursor.subject.object())?;
    validate_land_selection(engine, request, land)?;
    if ready_to_destroy(request) {
        return replacement_choice(engine, request, &cursor.object_group_selections, land)?
            .ok_or(EngineFault::InvalidInFlightChoices);
    }
    match request.phase {
        CoordinatedLandSelectionPhase::Tap { player } => {
            let player = *request
                .players
                .get(usize::try_from(player).map_err(|_| EngineFault::ProgramEvaluation)?)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            let choice = group(
                tap_candidates(engine.rules_query(), player, &request.tapped),
                usize::MAX,
            )?;
            Ok((player, choice))
        }
        CoordinatedLandSelectionPhase::ChoosePlains { creature, .. } => {
            let tapped = request
                .tapped
                .get(creature as usize)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            let choice = group(
                land_candidates(engine.rules_query(), land),
                plains_limit(request, creature, tapped.player),
            )?;
            Ok((tapped.player, choice))
        }
    }
}

fn ready_to_destroy(request: &CoordinatedLandSelectionInstruction) -> bool {
    match request.phase {
        CoordinatedLandSelectionPhase::Tap { player } => player as usize == request.players.len(),
        CoordinatedLandSelectionPhase::ChoosePlains { creature, .. } => {
            creature as usize == request.tapped.len()
        }
    }
}

type Destruction =
    Result<super::super::resolve::DestructionPlan, (PlayerId, ObjectGroupChoiceSpec)>;

fn destruction(
    engine: &MagicEngine,
    request: &CoordinatedLandSelectionInstruction,
    prior: &[ObjectGroupSelection],
    land: BasicLandType,
) -> Result<Destruction, EngineFault> {
    let selection = DestroySelection::Objects(
        land_candidates(engine.rules_query(), land)
            .into_iter()
            .filter(|object| !request.chosen_plains.contains(object))
            .map(ObjectReference::Live)
            .collect(),
    );
    let answers = prior
        .iter()
        .filter(|selection| selection.choice.minimum == 1)
        .map(|selection| match selection.objects.as_slice() {
            [object] => Ok(*object),
            _ => Err(EngineFault::InvalidInFlightChoices),
        })
        .collect::<Result<Vec<_>, _>>()?;
    match super::destruction::plan(engine, selection, true, &answers) {
        Ok(plan) => Ok(Ok(plan)),
        Err(error) => {
            let (player, candidates) = super::destruction::offered(engine, error)?;
            let mut choice = group(candidates, 1)?;
            choice.minimum = 1;
            Ok(Err((player, choice)))
        }
    }
}

pub(super) fn replacement_choice(
    engine: &MagicEngine,
    request: &CoordinatedLandSelectionInstruction,
    prior: &[ObjectGroupSelection],
    land: BasicLandType,
) -> Result<Option<(PlayerId, ObjectGroupChoiceSpec)>, EngineFault> {
    Ok(destruction(engine, request, prior, land)?.err())
}

fn set_request(
    evaluation: &mut ProgramEvaluation,
    request: CoordinatedLandSelectionInstruction,
) -> Result<(), EngineFault> {
    let Some(EvaluationRequest::CoordinatedLandSelection(current)) =
        evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    *current = request;
    Ok(())
}

fn tap_candidates(
    query: RulesQuery<'_>,
    player: PlayerId,
    already_tapped: &[CoordinatedLandSelectionTappedCreature],
) -> Vec<ObjectId> {
    let mut candidates = query.rules_objects_in(query.location(ZoneKind::Battlefield, None)).filter(|object| {
        !already_tapped.iter().any(|tapped| tapped.creature == *object)
            && query.controller(*object) == Some(player)
            && matches!(query.object(*object).map(|state| &state.role), Some(ObjectRole::Permanent(permanent)) if !permanent.tapped)
            && query.object_has_permanent_type(*object, PermanentType::Creature).unwrap_or(false)
            && query.current_characteristics(*object).is_ok_and(|characteristics| characteristics.colors.contains(ManaColor::White))
    }).collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates
}

fn land_candidates(query: RulesQuery<'_>, land: BasicLandType) -> Vec<ObjectId> {
    let mut candidates = query
        .rules_objects_in(query.location(ZoneKind::Battlefield, None))
        .filter(|object| is_named_land(query, *object, land))
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates
}

fn group(candidates: Vec<ObjectId>, cap: usize) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    Ok(ObjectGroupChoiceSpec {
        source: None,
        kind: super::super::ObjectGroupChoiceKind::CoordinatedLandSelection,
        minimum: 0,
        maximum: bounded_count(candidates.len().min(cap))?,
        ordered: false,
        candidates,
    })
}

fn plains_limit(
    request: &CoordinatedLandSelectionInstruction,
    start: u32,
    player: PlayerId,
) -> usize {
    taps_for(request, start, player).saturating_mul(2)
}

fn taps_for(request: &CoordinatedLandSelectionInstruction, start: u32, player: PlayerId) -> usize {
    request
        .tapped
        .iter()
        .skip(start as usize)
        .take_while(|row| row.player == player)
        .count()
}

pub(super) fn named_land_type(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<BasicLandType, EngineFault> {
    let query = engine.rules_query();
    let source = super::context::Context::load(query, object)?.source(query, object)?;
    Ok(super::super::text_words::basic_land_type(
        query,
        &source,
        BasicLandType::Plains,
    ))
}

fn is_named_land(query: RulesQuery<'_>, object: ObjectId, land: BasicLandType) -> bool {
    query
        .object_has_permanent_type(object, PermanentType::Land)
        .and_then(|is_land| {
            query
                .object_has_basic_land_type(object, land)
                .map(|has_type| is_land && has_type)
        })
        .unwrap_or(false)
}

fn unique_tapped_count(tapped: &[CoordinatedLandSelectionTappedCreature]) -> usize {
    tapped
        .iter()
        .map(|tapped| tapped.creature)
        .collect::<BTreeSet<_>>()
        .len()
}

fn next_index(index: u32) -> Result<u32, EngineFault> {
    index.checked_add(1).ok_or(EngineFault::ProgramEvaluation)
}

fn bounded_count(count: usize) -> Result<u32, EngineFault> {
    u32::try_from(count).map_err(|_| EngineFault::ProgramEvaluation)
}
