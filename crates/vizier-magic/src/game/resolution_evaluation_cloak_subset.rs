//! A staged, untargeted subset choice; earlier modes commit before candidates are read.
use super::Step;
use crate::game::command::{BoundaryPlan, faulted};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{CauseRef, EvaluationRequest, ObjectRole, ProgramEvaluation, ZoneKind};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    instruction(engine).is_some()
}
fn instruction(engine: &MagicEngine) -> Option<PlayerId> {
    match engine
        .in_flight
        .as_ref()?
        .evaluation
        .as_ref()?
        .requests
        .front()?
    {
        EvaluationRequest::CloakSubset(player) => Some(*player),
        _ => None,
    }
}
fn candidates(engine: &MagicEngine, player: PlayerId) -> Result<Vec<ObjectId>, EngineFault> {
    let Some(disguise) = engine
        .pack
        .catalog()
        .registries
        .mechanics
        .id_for("disguise")
    else {
        return Ok(Vec::new());
    };
    let Some(creature) = engine.pack.creature_type() else {
        return Ok(Vec::new());
    };
    let mut result = Vec::new();
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let Some(state) = engine.state.objects().get(*object) else {
            continue;
        };
        if engine.controller(*object) != Some(player)
            || !matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            || state
                .representation
                .card_like()
                .is_none_or(|card| card.face.face_down.is_some())
        {
            continue;
        }
        let values = engine
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if values.type_line.card_types.contains(&creature)
            && values.abilities.iter().any(|id| {
                engine
                    .pack
                    .catalog()
                    .ability(*id)
                    .is_some_and(|ability| ability.mechanic == disguise)
            })
        {
            result.push(*object);
        }
    }
    result.sort_unstable();
    Ok(result)
}
fn remaining(
    engine: &MagicEngine,
    player: PlayerId,
    chosen: &[ObjectId],
) -> Result<Vec<ObjectId>, EngineFault> {
    let candidates = candidates(engine, player)?;
    if chosen
        .iter()
        .enumerate()
        .any(|(i, id)| !candidates.contains(id) || chosen[..i].contains(id))
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(candidates
        .into_iter()
        .filter(|id| !chosen.contains(id))
        .collect())
}
pub(in crate::game) fn current_candidates(
    engine: &MagicEngine,
    object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    let cursor = engine.in_flight.as_ref()?;
    (cursor.subject.object_opt() == Some(object)).then_some(())?;
    remaining(engine, instruction(engine)?, chosen).ok()
}
pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    player: PlayerId,
) -> Result<(), EngineFault> {
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if cursor.decision_player != player || *candidates != remaining(engine, player, chosen)? {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}
pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    player: PlayerId,
) -> Result<Step, EngineFault> {
    let candidates = candidates(view, player)?;
    let decision = if candidates.is_empty() {
        evaluation.requests.pop_front();
        None
    } else {
        Some((
            player,
            InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            },
        ))
    };
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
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
pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selected: Option<ObjectId>,
    cursor: &InFlightAction,
) -> MagicOutcome {
    let Some(EvaluationRequest::CloakSubset(player)) = cursor
        .evaluation
        .as_ref()
        .and_then(|evaluation| evaluation.requests.front())
    else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let player = *player;
    let InFlightStage::ObjectChoice { chosen, .. } = &cursor.stage else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let mut chosen = chosen.clone();
    if let Some(id) = selected {
        if !remaining(engine, player, &chosen).is_ok_and(|candidates| candidates.contains(&id)) {
            return faulted(EngineFault::InvalidInFlightChoices);
        }
        chosen.push(id);
        let candidates = match remaining(engine, player, &chosen) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        if !candidates.is_empty() {
            engine.in_flight = Some(cursor.clone());
            return super::choice::continue_choice(
                engine,
                player,
                InFlightStage::ObjectChoice { candidates, chosen },
                cursor.evaluation.clone().expect("validated cloak request"),
                false,
            );
        }
    }
    if chosen.is_empty() {
        let mut evaluation = cursor.evaluation.clone().expect("validated cloak request");
        evaluation.requests.pop_front();
        engine.in_flight = Some(cursor.clone());
        return super::run(engine, meta, object, evaluation, None);
    }
    let (effects, middle) = match crate::game::cloak_pile::plan(
        engine,
        meta,
        object,
        &chosen,
        crate::game::cloak_pile::Arrival::cloaked(player, false),
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let plan = BoundaryPlan {
        before: effects.mutations,
        before_zone_change_batches: effects.before_zone_change_batches,
        middle,
        zone_change_batches: vec![effects.requests],
        ..Default::default()
    };
    let mut evaluation = cursor.evaluation.clone().expect("validated cloak request");
    evaluation.requests.pop_front();
    engine.in_flight = Some(cursor.clone());
    super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    )
}
