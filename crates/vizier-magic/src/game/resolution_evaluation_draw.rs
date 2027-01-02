//! Keep evaluated draw operands live while the shared replacement pipeline asks.

use super::{Choice, Step, observe_draw, run, stage_prepared};
use crate::game::command::{BoundaryPlan, BoundaryPreparation, InitialMutation, faulted};
use crate::game::evaluator::ProgramEffect;
use crate::game::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, RuleReplacementProposal,
};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, DrawInstruction, DrawObservation, EffectId, EvaluatedProposal, ProgramEvaluation,
};
use vizier_core::ObjectId;

pub(super) fn evaluated_request(effects: &[ProgramEffect]) -> Option<DrawInstruction> {
    match effects {
        [ProgramEffect::Proposal(EvaluatedProposal::Draw { player, count })] if *count > 0 => {
            Some(DrawInstruction {
                player: *player,
                count: *count,
                observation: None,
            })
        }
        [
            ProgramEffect::DrawRevealDiscardUnlessCardTypes {
                player,
                allowed_type_mask,
            },
        ] => Some(DrawInstruction {
            player: *player,
            count: 1,
            observation: Some(DrawObservation::RevealAndDiscardUnlessCardTypes {
                allowed_type_mask: *allowed_type_mask,
                discard_nonmatching: false,
            }),
        }),
        _ => None,
    }
}

/// A replacement body must finish before the next draw or the decision
/// using the receipt. Both requests belong to the same IR action.
pub(super) fn awaits_retained_draw(evaluation: &ProgramEvaluation) -> bool {
    use crate::state::EvaluationRequest;
    matches!(
        evaluation.requests.front(),
        Some(
            EvaluationRequest::Draw(DrawInstruction {
                observation: Some(DrawObservation::RetainCard),
                ..
            }) | EvaluationRequest::Discard(crate::state::DiscardInstruction {
                only_if_drawn: true,
                ..
            })
        )
    )
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    context: &super::context::Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: DrawInstruction,
) -> Result<Step, EngineFault> {
    let interrupt = crate::game::miracle::draw::may_interrupt(view, request);
    let staged_request = if split(view, request, interrupt) {
        DrawInstruction {
            count: 1,
            ..request
        }
    } else {
        request
    };
    let mut plan = context.plan_evaluation(
        view,
        object,
        evaluation,
        vec![ProgramEffect::Proposal(EvaluatedProposal::Draw {
            player: request.player,
            count: staged_request.count,
        })],
        false,
    )?;
    plan.draws = vec![staged_request];
    // Only the resolution prefix may commit before the choice. Replacement
    // mutations remain speculative until every decision for this request is answered.
    let mut prefix = plan.clone();
    prefix.draws.clear();
    let mut later = request.count - staged_request.count;
    let preparation = view.prepare_draws(plan, &mut later)?;
    let taken = later == 0;
    let (plan, decision) = match preparation {
        BoundaryPreparation::Ready(plan) => (*plan, None),
        other => (prefix, Some(choice(view, other)?)),
    };
    // What the instruction says about "that card" is not said about a card
    // that a body draws in place of the instructed one (rule 614.11).
    let instructed = !view.pack.has_draw_bodies() || draws_instructed_card(&plan);
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    let mut result = Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    };
    if result.decision.is_none() {
        super::bounded_draws::record_draw(evaluation, staged_request, &result.events)?;
        evaluation.requests.pop_front();
        let remainder =
            (!taken && staged_request.count < request.count).then_some(DrawInstruction {
                count: request.count - staged_request.count,
                ..request
            });
        if interrupt
            && let Some(card) = crate::game::miracle::draw::offered(
                crate::game::query::RulesQuery::new(
                    &result.state,
                    &view.pack,
                    &view.characteristic_rules,
                ),
                &view.pack,
                &result.events,
                request.player,
            )
        {
            evaluation
                .requests
                .push_front(crate::state::EvaluationRequest::MiracleReveal { card, remainder });
            let query = crate::game::query::RulesQuery::new(
                &result.state,
                &view.pack,
                &view.characteristic_rules,
            );
            let offered = crate::game::miracle::draw::stage(query, &view.pack, card)?;
            result.decision = Some((request.player, offered));
        } else if let Some(draw) = remainder {
            evaluation
                .requests
                .push_front(crate::state::EvaluationRequest::Draw(draw));
        }
        if instructed && request.observation == Some(DrawObservation::RevealOnly) {
            super::draw_cast::record_drawn(evaluation, &result.events, request.player)?;
        }
    }
    if result.decision.is_none()
        && instructed
        && let Some(DrawObservation::RevealAndDiscardUnlessCardTypes {
            allowed_type_mask, ..
        }) = request.observation
    {
        observe_draw(view, &mut result, request.player, allowed_type_mask)?;
    }
    Ok(result)
}

/// Whether the plan still draws an instructed card that the instruction says
/// more about. The planner gives no observation to a draw that a body makes.
fn draws_instructed_card(plan: &BoundaryPlan) -> bool {
    plan.draws.iter().any(|draw| draw.observation.is_some())
        || plan.ordered_draws.iter().any(|mutation| {
            matches!(mutation, InitialMutation::Draw(draw) if draw.observation.is_some())
        })
}

// A replacement body may take the rest of an ordinary draw instruction.
// Keep the remaining observed draws in this cursor so that they retain
// the observation while the replacement itself has none (rule 121.6).
fn split(engine: &MagicEngine, request: DrawInstruction, interrupt: bool) -> bool {
    use crate::game::draw_body_replacement::{draws_one_at_a_time, watches};
    draws_one_at_a_time(engine, request.player, interrupt)
        || request.observation == Some(DrawObservation::RetainCard)
            && request.count > 1
            && watches(engine, request.player)
}

fn preparation(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<BoundaryPreparation, EngineFault> {
    let request = cursor
        .evaluation
        .as_ref()
        .and_then(crate::state::ProgramEvaluation::pending_draw)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let count = if split(engine, request, false) {
        1
    } else {
        request.count
    };
    engine.prepare_draws(
        BoundaryPlan {
            draws: vec![DrawInstruction { count, ..request }],
            ..BoundaryPlan::default()
        },
        &mut (request.count - count),
    )
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: DrawInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(engine, request)?;
    let (player, stage) = choice(engine, preparation(engine, cursor)?)?;
    if player != cursor.decision_player || stage != cursor.stage {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: DrawInstruction,
) -> Result<(), EngineFault> {
    if request.count <= 0
        || !engine.active_game().players.contains_key(&request.player)
        || request.observation.is_some_and(|observation| {
            (request.count != 1
                && !matches!(
                    observation,
                    DrawObservation::RevealOnly | DrawObservation::RetainCard
                ))
                || matches!(
                    observation,
                    DrawObservation::RevealAndDiscardUnlessCardTypes {
                        discard_nonmatching: true,
                        ..
                    }
                )
        })
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(in crate::game) fn rebuild_remaining_draws(
    engine: &MagicEngine,
    object: ObjectId,
    player: vizier_core::PlayerId,
    remaining: i64,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = super::rebuild_draw_prefix(engine, object, player)?;
    let Some(crate::state::EvaluationRequest::Draw(request)) = evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if remaining <= 0 || request.count < remaining || request.player != player {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    request.count = remaining;
    super::draw_cast::restore_drawn(engine, &mut evaluation, player)?;
    Ok(evaluation)
}

pub(in crate::game) fn replacement_effect(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<EffectId> {
    match cursor.subject {
        InFlightSubject::SpecialAction(effect) => Some(effect),
        InFlightSubject::ResolutionAbility(_) => match preparation(engine, cursor).ok()? {
            BoundaryPreparation::DrawSelection { effect, .. }
            | BoundaryPreparation::OutsideCard { effect, .. } => Some(effect),
            _ => None,
        },
        _ => None,
    }
}

fn choice(engine: &MagicEngine, preparation: BoundaryPreparation) -> Result<Choice, EngineFault> {
    match preparation {
        BoundaryPreparation::DrawSelection { player, spec, .. } => Ok((
            player,
            InFlightStage::ObjectGroupChoice {
                source: spec.source,
                kind: spec.kind,
                minimum: spec.minimum,
                maximum: spec.maximum,
                ordered: spec.ordered,
                candidates: spec.candidates,
            },
        )),
        BoundaryPreparation::OutsideCard {
            player,
            source,
            candidates,
            ..
        } => Ok((
            player,
            InFlightStage::ComponentChoice {
                source,
                candidates,
                chosen: None,
            },
        )),
        BoundaryPreparation::DrawReplacement {
            proposal: proposal @ RuleReplacementProposal::Draw { .. },
            options,
        } => Ok((
            crate::game::skip_replacement::draw_choice_player(
                engine,
                &proposal,
                &options,
                engine
                    .in_flight
                    .as_ref()
                    .map(|cursor| cursor.rule_replacement_selections.as_slice())
                    .unwrap_or_default(),
            ),
            InFlightStage::ReplacementChoice { proposal, options },
        )),
        _ => Err(EngineFault::InvalidInFlightChoices),
    }
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let evaluation = cursor.evaluation.clone()?;
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return Some(faulted(EngineFault::InvalidInFlightCursor));
    };
    if evaluation.pending_draw().is_none() {
        return Some(faulted(EngineFault::InvalidInFlightCursor));
    }
    Some(run(engine, meta, object, evaluation, None))
}
