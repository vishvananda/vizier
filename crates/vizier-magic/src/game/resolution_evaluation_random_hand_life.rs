//! Resolve a random hand-card reveal followed by its conditional life payment.

use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::{Step, run, stage_prepared};
use crate::game::command::{BoundaryPlan, faulted};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::query::RulesQuery;
use crate::game::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, life_paid_mana, random_discard,
};
use crate::state::{
    CauseRef, EvaluationRequest, MagicEventKind, ObjectReference, ProgramEvaluation,
    RandomHandLifeInstruction, RegionRandomSelectionEvent, RulesSource, ZoneKind,
};

fn instruction(cursor: &InFlightAction) -> Option<RandomHandLifeInstruction> {
    match cursor.evaluation.as_ref()?.requests.front()? {
        EvaluationRequest::RandomHandLife(request) => Some(*request),
        _ => None,
    }
}

fn life_cost(engine: &MagicEngine, card: ObjectId) -> Option<i64> {
    let definition = engine.card_definition(card)?;
    if engine.pack.is_land(definition) {
        return Some(1);
    }
    // Both halves of a split card count in a hand (rules 709.4b and 202.3d).
    engine
        .rules_query()
        .object_reference_mana_value(&ObjectReference::Live(card))
        .map(vizier_core::CheckedI64::get)
}

fn decision_card(cursor: &InFlightAction, object: ObjectId) -> Option<ObjectId> {
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return None;
    };
    let ([candidate], [card]) = (candidates.as_slice(), chosen.as_slice()) else {
        return None;
    };
    (*candidate == object).then_some(*card)
}

fn card_is_in_hand(engine: &MagicEngine, player: PlayerId, card: ObjectId) -> bool {
    engine
        .rules_query()
        .object(card)
        .is_some_and(|object| object.location == engine.location(ZoneKind::Hand, Some(player)))
}

fn discard_plan(
    query: RulesQuery<'_>,
    player: PlayerId,
    card: ObjectId,
) -> Result<BoundaryPlan, EngineFault> {
    let hand = query.location(ZoneKind::Hand, Some(player));
    if query
        .object(card)
        .is_none_or(|object| object.location != hand)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let request = crate::game::discard_replacement::request(query, &ObjectReference::Live(card))?
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    Ok(BoundaryPlan {
        zone_change_batches: vec![vec![request]],
        ..BoundaryPlan::default()
    })
}

fn reveal_plan(
    view: &MagicEngine,
    object: ObjectId,
    selected: &[ObjectId],
    selection: RegionRandomSelectionEvent,
) -> Result<BoundaryPlan, EngineFault> {
    let mut before = super::resolution_prefix(view, object).before;
    before.push(MagicEventKind::RegionRandomSelection(Box::new(selection)));
    let query = view.rules_query();
    let viewers = view.participating_players();
    let mut grants = crate::game::knowledge::objects_mutations(
        query,
        &RulesSource::Object(ObjectReference::Live(object)),
        &viewers,
        selected,
    )?;
    crate::game::knowledge::record_public_zone_reveal(query, &viewers, selected, &mut grants);
    before.extend(grants);
    Ok(BoundaryPlan {
        before,
        ..BoundaryPlan::default()
    })
}

fn validate_instruction(
    engine: &MagicEngine,
    request: RandomHandLifeInstruction,
) -> Result<(), EngineFault> {
    if !engine.active_game().players.contains_key(&request.player) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: RandomHandLifeInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(engine, request)?;
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if cursor.decision_player != request.player {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let card = decision_card(cursor, object).ok_or(EngineFault::InvalidInFlightCursor)?;
    let life = life_cost(engine, card).ok_or(EngineFault::InvalidInFlightCursor)?;
    if !card_is_in_hand(engine, request.player, card)
        || !life_paid_mana::can_pay_life(engine.rules_query(), request.player, life.cast_unsigned())
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(in crate::game) fn current_candidates(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Vec<ObjectId>> {
    let cursor = engine.in_flight.as_ref()?;
    let request = instruction(cursor)?;
    validate(engine, cursor, request).ok()?;
    Some(vec![object])
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    _context: &super::context::Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: RandomHandLifeInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, request)?;
    let hand = view.location(ZoneKind::Hand, Some(request.player));
    let candidates = view.objects_in(hand).to_vec();
    let rng_before = view.rules_query().rng_snapshot();
    let Some((selected, rng_after, draws)) = (!candidates.is_empty())
        .then(|| random_discard::select(candidates.clone(), 1, rng_before))
        .transpose()?
    else {
        evaluation.requests.pop_front();
        let (state, initial, events) =
            stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
        return Ok(Step {
            state,
            initial,
            events,
            decision: None,
            pending: None,
            complete: false,
            work_required: None,
        });
    };
    let card = selected[0];
    let life = life_cost(view, card).ok_or(EngineFault::InvalidResolutionEffect)?;
    let prefix = reveal_plan(
        view,
        object,
        &selected,
        RegionRandomSelectionEvent {
            game: view.rules_query().address().game,
            region: hand.region,
            candidates,
            selected: selected.clone(),
            rng_before,
            rng_after,
            draws,
        },
    )?;
    let (state, initial, events) = stage_prepared(view, object, cause, prefix)?;
    if !life_paid_mana::can_pay_life(
        view.query_environment().query(&state),
        request.player,
        life.cast_unsigned(),
    ) {
        evaluation.requests.pop_front();
        let pending = discard_plan(view.query_environment().query(&state), request.player, card)?;
        return Ok(Step {
            state,
            initial,
            events,
            decision: None,
            pending: Some(pending),
            complete: false,
            work_required: None,
        });
    }
    Ok(Step {
        state,
        initial,
        events,
        decision: Some((
            request.player,
            InFlightStage::ObjectChoice {
                candidates: vec![object],
                chosen: vec![card],
            },
        )),
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    pay: bool,
    cursor: &mut InFlightAction,
) -> MagicOutcome {
    let Some(request) = instruction(cursor) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(card) = decision_card(cursor, object) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if validate_instruction(engine, request).is_err()
        || !card_is_in_hand(engine, request.player, card)
    {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    evaluation.requests.pop_front();
    let Some(life) = life_cost(engine, card) else {
        return faulted(EngineFault::InvalidResolutionEffect);
    };
    let plan = if pay {
        if !life_paid_mana::can_pay_life(engine.rules_query(), request.player, life.cast_unsigned())
        {
            return faulted(EngineFault::InvalidInFlightChoices);
        }
        let before = match engine.player(request.player) {
            Some(player) => player.life,
            None => return faulted(EngineFault::DrawPlayer),
        };
        let Some(after) = before.checked_sub(CheckedI64::new(life)).ok() else {
            return faulted(EngineFault::InvalidResolutionEffect);
        };
        BoundaryPlan {
            middle: vec![MagicEventKind::LifeChanged {
                game: engine.state.active_game_id(),
                player: request.player,
                before,
                after,
            }],
            ..BoundaryPlan::default()
        }
    } else {
        match discard_plan(engine.rules_query(), request.player, card) {
            Ok(plan) => plan,
            Err(error) => return faulted(error),
        }
    };
    engine.in_flight = Some(cursor.clone());
    run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    )
}
