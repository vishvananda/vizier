//! Resolution-time waterbend uses the ordinary payment decision and reducer.
use super::{Prefix, Step, run, stage_prepared};
use crate::game::command::{BoundaryPlan, faulted, rejected};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{
    CauseRef, DiscardInstruction, EvaluationRequest, MagicEventKind, StackChoices,
    WaterbendInstruction,
};
use vizier_core::ObjectId;

pub(in crate::game) fn current(engine: &MagicEngine) -> Option<WaterbendInstruction> {
    let cursor = engine.in_flight.as_ref()?;
    let EvaluationRequest::Waterbend(request) = cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    Some(*request)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: WaterbendInstruction,
) -> Result<(), EngineFault> {
    if cursor.decision_player != request.player
        || !matches!(&cursor.stage, InFlightStage::Payment(choices) if *choices == StackChoices::default())
        || !engine.active_game().players.contains_key(&request.player)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    request: WaterbendInstruction,
) -> Result<Step, EngineFault> {
    let (state, initial, events) =
        stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some((
            request.player,
            InFlightStage::Payment(StackChoices::default()),
        )),
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    sources: Option<&[ManaAbilityActivation]>,
) -> MagicOutcome {
    let Some(request) = current(engine) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(cursor) = engine.in_flight.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let mut evaluation = cursor.evaluation.clone().expect("waterbend evaluation");
    evaluation.requests.pop_front();
    let mut plan = BoundaryPlan::default();
    if let Some(sources) = sources {
        let floating = engine.floating_for(Some(&cursor), request.player);
        let mut mana = floating.chosen;
        let sources = match engine.source_activation_plan_for_subject(
            request.player,
            cursor.subject,
            sources,
            &cursor.activated_special_mana,
            Some(&cursor.source_mana_rewards),
            &mut mana,
        ) {
            Ok(plan) => plan,
            Err(error) => return rejected(error),
        };
        let permissions = engine.mana_spend_permissions_for_subject(request.player, cursor.subject);
        let Some(mut payment) = crate::game::mana::spend_mana(
            &mana,
            &[crate::state::ManaRequirement::Generic(
                i64::from(request.cost).into(),
            )],
            &engine.mana_spend_kind_for_subject(cursor.subject),
            &permissions,
            engine.unlimited_mana_for(request.player),
        ) else {
            return rejected(CommandRejection::CannotPay);
        };
        crate::game::payment::waterbend::finalize(&mut payment, engine.state.next_event);
        plan.before = sources.mutations;
        plan.before_zone_change_batches = sources.zone_change_batches;
        plan.mana_activations = sources.mana_activations;
        plan.middle.push(MagicEventKind::ManaChanged {
            game: engine.state.active_game_id(),
            player: request.player,
            before: engine.player(request.player).expect("payer").mana.clone(),
            after: floating.kept.into_iter().chain(payment.remaining).collect(),
        });
    } else if request.discard_count > 0 {
        // The shared evaluator must see the discard only after the cost decision.
        evaluation
            .requests
            .push_front(EvaluationRequest::Discard(DiscardInstruction {
                player: request.player,
                chooser: request.player,
                count: i64::from(request.discard_count),
                only_if_drawn: false,
                revealed_spell_types: None,
            }));
        return run(
            engine,
            meta,
            object,
            evaluation,
            Some(Prefix::RefreshRequest(plan)),
        );
    }
    run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::FinishRequest(plan)),
    )
}
