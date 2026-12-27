//! Suspend before a destruction instruction applies any of its replacements.
//! The ordinary typed evaluator remains at the instruction's input boundary;
//! the object-choice answer stream is the only extra continuation data.
use super::{Step, context::Context};
use crate::game::damage_death_replacement::{DeathAnswer, DeathChoice, DeathPlan};
use crate::game::destruction_protection;
use crate::game::evaluator::{DestroySelection, ProgramEffect};
use crate::game::in_flight::{
    InFlightAction, InFlightStage, RuleReplacementProposal, RuleReplacementSelection,
};
use crate::game::umbra_armor::{PlanError, Protection};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{CauseRef, EvaluationValue, ProgramEvaluation, ZoneMoveReason};
use std::collections::BTreeSet;
use vizier_core::{ObjectId, PlayerId};

#[derive(Clone)]
struct Proposal {
    selection: DestroySelection,
    regeneration_allowed: bool,
    controller_payments: Option<(i64, i64)>,
    result: Option<u16>,
}

pub(in crate::game) struct Receipt {
    result: u16,
    requested: BTreeSet<ObjectId>,
}

fn proposal(effects: &[ProgramEffect]) -> Option<Proposal> {
    match effects {
        [
            ProgramEffect::Destroy {
                selection,
                regeneration_allowed,
            },
        ] => Some(Proposal {
            selection: selection.clone(),
            regeneration_allowed: *regeneration_allowed,
            controller_payments: None,
            result: None,
        }),
        [
            ProgramEffect::DestroyWithResult {
                objects,
                regeneration_allowed,
                result,
            },
        ] => Some(Proposal {
            selection: DestroySelection::Objects(objects.clone()),
            regeneration_allowed: *regeneration_allowed,
            controller_payments: None,
            result: Some(*result),
        }),
        [
            ProgramEffect::DestroyObjectsThenDamageControllersUnlessPaid {
                objects,
                regeneration_allowed,
                damage,
                payment,
            },
        ] => Some(Proposal {
            selection: DestroySelection::Objects(objects.clone()),
            regeneration_allowed: *regeneration_allowed,
            controller_payments: Some((*damage, *payment)),
            result: None,
        }),
        _ => None,
    }
}

fn chosen(cursor: &InFlightAction) -> Option<&[ObjectId]> {
    let InFlightStage::ObjectChoice { chosen, .. } = &cursor.stage else {
        return None;
    };
    cursor
        .evaluation
        .as_ref()?
        .requests
        .is_empty()
        .then_some(chosen)
}

pub(in crate::game) fn plan(
    engine: &MagicEngine,
    selection: DestroySelection,
    regeneration_allowed: bool,
    answers: &[ObjectId],
) -> Result<crate::game::resolve::DestructionPlan, PlanError> {
    let objects = engine.destroyed_objects(selection)?;
    let mut selections = Vec::new();
    let mut answers = answers.iter();
    loop {
        match crate::game::umbra_armor::plan_with_choices(
            engine.rules_query(),
            objects.iter().copied(),
            regeneration_allowed,
            &mut crate::game::regeneration::CombatProgress::new(),
            &selections,
        ) {
            Ok(plan) => {
                if answers.next().is_some() {
                    return Err(EngineFault::InvalidInFlightChoices.into());
                }
                return Ok(plan);
            }
            Err(PlanError::Fault(fault)) => return Err(PlanError::Fault(fault)),
            Err(PlanError::Choice { target, options }) => {
                let Some(answer) = answers.next() else {
                    return Err(PlanError::Choice { target, options });
                };
                let protection = options
                    .iter()
                    .find(|protection| match protection {
                        Protection::Aura(source) => source == answer,
                        Protection::AuraIndestructible { aura, .. } => aura == answer,
                        Protection::Regeneration(_) | Protection::StaticRegeneration(_) => {
                            target == *answer
                        }
                        Protection::DamageRemoval(_)
                        | Protection::ShieldCounter
                        | Protection::CounterRemoval(_) => false,
                    })
                    .copied()
                    .ok_or(EngineFault::InvalidInFlightChoices)?;
                selections.push((target, protection));
            }
        }
    }
}

fn plan_bound(
    engine: &MagicEngine,
    proposal: Proposal,
    answers: &[RuleReplacementSelection],
) -> Result<crate::game::resolve::DestructionPlan, PlanError> {
    if proposal.controller_payments.is_some() {
        return Err(EngineFault::InvalidInFlightCursor.into());
    }
    let query = engine.rules_query();
    let objects = engine.destroyed_objects(proposal.selection)?;
    destruction_protection::replay_spell(query, answers, |choices| {
        crate::game::umbra_armor::plan_with_protections(
            query,
            objects.iter().copied(),
            proposal.regeneration_allowed,
            &mut crate::game::regeneration::CombatProgress::new(),
            choices,
            true,
            true,
        )
    })
}

/// The next question of a destruction: a protection of a permanent (rule
/// 616.1) or the destination of a permanent that would die.
pub(in crate::game) enum Question {
    Protection(PlayerId, Box<InFlightStage>),
    Death(DeathChoice),
}

enum Settled {
    Done(crate::game::resolve::DestructionPlan),
    Ask(Question),
}

/// Apply the answers: protections come first, then the destinations. The
/// destinations are asked after every protection, so a permanent that is not
/// destroyed is in no question.
fn settled(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    proposal: Proposal,
    answers: &[RuleReplacementSelection],
) -> Result<Settled, EngineFault> {
    let (protections, deaths) = crate::game::state_based_death_choice::split_history(answers)?;
    match plan_bound(engine, proposal, protections) {
        Err(PlanError::Choice { target, options }) if deaths.is_empty() => {
            let (chooser, stage) = destruction_protection::offered(
                engine.rules_query(),
                target,
                &options,
                Vec::new(),
            )?;
            Ok(Settled::Ask(Question::Protection(chooser, Box::new(stage))))
        }
        Err(PlanError::Choice { .. }) => Err(EngineFault::InvalidInFlightChoices),
        Err(PlanError::Fault(fault)) => Err(fault),
        // The answer to a coin batch carries no destinations.
        Ok(destruction) if super::object_coins::pending(evaluation).is_some() => {
            Ok(Settled::Done(destruction))
        }
        Ok(destruction) => death_destinations(engine, destruction, &deaths),
    }
}

/// Without a choice between outcomes the requests stay as they are, and the
/// zone change applies the replacements of each death.
fn death_destinations(
    engine: &MagicEngine,
    mut destruction: crate::game::resolve::DestructionPlan,
    answers: &[DeathAnswer],
) -> Result<Settled, EngineFault> {
    let query = engine.rules_query();
    Ok(
        match crate::game::damage_death_replacement::plan(
            &engine.state,
            &engine.pack,
            query.characteristic_rules,
            &destruction.requests,
            Some(answers),
        )? {
            DeathPlan::Complete(requests) => {
                if !answers.is_empty() {
                    destruction.requests = requests;
                }
                Settled::Done(destruction)
            }
            DeathPlan::Choice(choice) => Settled::Ask(Question::Death(choice)),
        },
    )
}

impl Question {
    fn stage(self, engine: &MagicEngine) -> Result<(PlayerId, InFlightStage), EngineFault> {
        match self {
            Self::Protection(chooser, stage) => Ok((chooser, *stage)),
            Self::Death(choice) => Ok((
                engine
                    .rules_query()
                    .surviving_rule_chooser(choice.controller)
                    .ok_or(EngineFault::DecisionRouting)?,
                InFlightStage::ReplacementChoice {
                    proposal: RuleReplacementProposal::DeathZoneMove {
                        target: choice.target,
                        player: choice.controller,
                        prior_objects: Vec::new(),
                    },
                    options: crate::game::state_based_death_choice::options(&choice)?,
                },
            )),
        }
    }
}

pub(in crate::game) fn bound_question(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
    answers: &[RuleReplacementSelection],
) -> Result<Question, EngineFault> {
    let (_, proposal) = next_proposal(engine, object, evaluation)?;
    match settled(engine, evaluation, proposal, answers)? {
        Settled::Ask(question) => Ok(question),
        Settled::Done(_) => Err(EngineFault::InvalidInFlightChoices),
    }
}

pub(in crate::game) fn bound_choice_at_input(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
    answers: &[RuleReplacementSelection],
) -> Result<(PlayerId, InFlightStage), EngineFault> {
    bound_question(engine, object, evaluation, answers)?.stage(engine)
}

pub(in crate::game) fn offered(
    engine: &MagicEngine,
    error: PlanError,
) -> Result<(PlayerId, Vec<ObjectId>), EngineFault> {
    let PlanError::Choice { target, options } = error else {
        let PlanError::Fault(fault) = error else {
            unreachable!()
        };
        return Err(fault);
    };
    let controller = engine
        .rules_query()
        .current_controller(target)
        .map_err(|_| EngineFault::Characteristics)?
        .ok_or(EngineFault::CreatureOwner)?;
    let chooser = engine
        .rules_query()
        .surviving_rule_chooser(controller)
        .ok_or(EngineFault::DecisionRouting)?;
    let candidates = options
        .into_iter()
        .map(|protection| match protection {
            Protection::Aura(source) | Protection::AuraIndestructible { aura: source, .. } => {
                Ok(source)
            }
            Protection::Regeneration(_) | Protection::StaticRegeneration(_) => Ok(target),
            Protection::DamageRemoval(_)
            | Protection::ShieldCounter
            | Protection::CounterRemoval(_) => Err(EngineFault::InvalidInFlightChoices),
        })
        .collect::<Result<_, _>>()?;
    Ok((chooser, candidates))
}

fn next_proposal(
    engine: &MagicEngine,
    object: ObjectId,
    before: &ProgramEvaluation,
) -> Result<(ProgramEvaluation, Proposal), EngineFault> {
    let context = Context::load(engine.rules_query(), object)?;
    let mut after = before.clone();
    if let Some(request) = super::object_coins::pending(before) {
        if !request.complete()
            || !request.valid_progress()
            || request.player != context.controller()
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        after.requests.pop_front();
        return Ok((
            after,
            Proposal {
                selection: DestroySelection::Objects(
                    request
                        .tails
                        .iter()
                        .copied()
                        .map(crate::state::ObjectReference::Live)
                        .collect(),
                ),
                regeneration_allowed: request.regeneration_allowed,
                controller_payments: None,
                result: None,
            },
        ));
    }
    let chunk = context.resume(engine.rules_query(), object, &mut after, u64::MAX)?;
    let proposal = proposal(&chunk.effects).ok_or(EngineFault::InvalidInFlightCursor)?;
    if chunk.fizzled {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok((after, proposal))
}

pub(in crate::game) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let cursor = engine.in_flight.as_ref()?;
    let answers = chosen(cursor)?;
    if cursor.subject.object_opt() != Some(object) {
        return None;
    }
    choice_at_input(engine, object, cursor.evaluation.as_ref()?, answers)
}

pub(in crate::game) fn choice_at_input(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
    answers: &[ObjectId],
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let (_, proposal) = next_proposal(engine, object, evaluation).ok()?;
    offered(
        engine,
        plan(
            engine,
            proposal.selection,
            proposal.regeneration_allowed,
            answers,
        )
        .err()?,
    )
    .ok()
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let (player, expected) = current_choice(engine, cursor.subject.object())
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let InFlightStage::ObjectChoice { candidates, .. } = &cursor.stage else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if player != cursor.decision_player
        || !crate::game::object_choice::same_candidate_set(&expected, candidates)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    before: &ProgramEvaluation,
    cause: CauseRef,
    effects: &[ProgramEffect],
) -> Result<Option<Step>, EngineFault> {
    let Some(proposal) = proposal(effects) else {
        return Ok(None);
    };
    let answers = view
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.evaluation.as_ref() == Some(before))
        .and_then(chosen)
        .unwrap_or_default();
    let use_bound_offers = answers.is_empty() && proposal.controller_payments.is_none();
    if use_bound_offers {
        match plan_bound(view, proposal.clone(), &[]) {
            Ok(destruction) => {
                let destruction = match death_destinations(view, destruction, &[])? {
                    Settled::Done(destruction) => destruction,
                    Settled::Ask(question) => {
                        *evaluation = rebuild_bound_inputs(view, object, &[])
                            .ok()
                            .filter(|(_, after)| after == &*evaluation)
                            .map_or_else(|| before.clone(), |(input, _)| input);
                        let decision = question.stage(view)?;
                        return suspended(view, object, cause, decision).map(Some);
                    }
                };
                return Ok(Some(stage_destruction(
                    view,
                    object,
                    evaluation,
                    cause,
                    destruction,
                    proposal.result,
                )?));
            }
            Err(PlanError::Choice { target, options })
                if destruction_protection::needs_effect_identity(&options) =>
            {
                if let Ok((input, after)) = rebuild_bound_inputs(view, object, &[])
                    && after == *evaluation
                {
                    *evaluation = input;
                    let decision = destruction_protection::offered(
                        view.rules_query(),
                        target,
                        &options,
                        Vec::new(),
                    )?;
                    return suspended(view, object, cause, decision).map(Some);
                }
            }
            Err(PlanError::Fault(error)) => return Err(error),
            Err(PlanError::Choice { .. }) => {}
        }
    }
    let result = plan(
        view,
        proposal.selection,
        proposal.regeneration_allowed,
        answers,
    );
    match result {
        Err(error) => {
            let (chooser, candidates) = offered(view, error)?;
            // Work slices can stop partway through the pure operand setup.
            // Use the replayable input boundary for both the live choice and
            // an independent recipient root whenever that prefix is available.
            *evaluation = rebuild_inputs(view, object, answers)
                .ok()
                .filter(|(_, after)| after == &*evaluation)
                .map_or_else(|| before.clone(), |(input, _)| input);
            let (state, initial, events) =
                super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
            Ok(Some(Step {
                state,
                initial,
                events,
                decision: Some((
                    chooser,
                    InFlightStage::ObjectChoice {
                        candidates,
                        chosen: answers.to_vec(),
                    },
                )),
                pending: None,
                complete: false,
                work_required: None,
            }))
        }
        Ok(destruction) => {
            if proposal.controller_payments.is_some() {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            Ok(Some(stage_destruction(
                view,
                object,
                evaluation,
                cause,
                destruction,
                proposal.result,
            )?))
        }
    }
}

/// Stage what the resolution did so far and wait for `decision`.
fn suspended(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    decision: (PlayerId, InFlightStage),
) -> Result<Step, EngineFault> {
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some(decision),
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn step_coin_batch(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<Step, EngineFault> {
    let (after, proposal) = next_proposal(view, object, evaluation)?;
    match plan_bound(view, proposal, &[]) {
        Ok(destruction) => {
            *evaluation = after;
            stage_destruction(view, object, evaluation, cause, destruction, None)
        }
        Err(PlanError::Choice { target, options }) => {
            let decision =
                destruction_protection::offered(view.rules_query(), target, &options, Vec::new())?;
            let (state, initial, events) =
                super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
            Ok(Step {
                state,
                initial,
                events,
                decision: Some(decision),
                pending: None,
                complete: false,
                work_required: None,
            })
        }
        Err(PlanError::Fault(error)) => Err(error),
    }
}

fn stage_destruction(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    destruction: crate::game::resolve::DestructionPlan,
    result: Option<u16>,
) -> Result<Step, EngineFault> {
    let (plan, receipt) = destruction_plan(view, object, evaluation, destruction, result)?;
    finish(view, object, evaluation, cause, plan, receipt)
}

pub(super) fn finish(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    plan: crate::game::command::BoundaryPlan,
    receipt: Option<Receipt>,
) -> Result<Step, EngineFault> {
    let (state, initial, events) = super::stage(view, object, cause, plan)?;
    if let Some(receipt) = receipt {
        let program = view
            .pack
            .catalog()
            .program(evaluation.program)
            .ok_or(EngineFault::AbilityProgram)?;
        if let Some((tag, objects)) = super::movement_result::graveyard_departures(
            view,
            program,
            &events,
            receipt.requested.clone(),
            vizier_rules::Register::new(receipt.result, vizier_rules::ValueType::ObjectSet),
        ) {
            evaluation
                .continuation
                .state
                .captures
                .insert(tag, EvaluationValue::ObjectSet(objects));
        }
        let destroyed = super::movement_result::committed_before(&events, receipt.requested);
        let output = evaluation
            .continuation
            .registers
            .values
            .get_mut(usize::from(receipt.result))
            .ok_or(EngineFault::ProgramEvaluation)?;
        if !matches!(output, Some(EvaluationValue::ObjectSet(objects)) if objects.is_empty()) {
            return Err(EngineFault::ProgramEvaluation);
        }
        *output = Some(EvaluationValue::ObjectSet(destroyed));
    }
    Ok(Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn validate_bound(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if !(evaluation.requests.is_empty()
        || evaluation.requests.len() == 1 && super::object_coins::pending(evaluation).is_some())
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let object = cursor
        .subject
        .object_opt()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let (chooser, stage) = bound_choice_at_input(
        engine,
        object,
        evaluation,
        &cursor.rule_replacement_selections,
    )?;
    if chooser != cursor.decision_player || stage != cursor.stage {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(in crate::game) fn resume_bound(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: crate::MagicCommand,
) -> MagicOutcome {
    use crate::game::command::{faulted, rejected};
    use crate::{CommandRejection, MagicCommand};
    let MagicCommand::ChooseReplacement {
        decision_id,
        decision_revision,
        option,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    if !cursor.matches_resume_meta(meta)
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.decision_player != meta.player
        || engine.validate_in_flight().is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let InFlightStage::ReplacementChoice {
        proposal:
            RuleReplacementProposal::Destruction { .. } | RuleReplacementProposal::DeathZoneMove { .. },
        options,
    } = &cursor.stage
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let Some(selected) = options
        .iter()
        .find(|candidate| candidate.id == option)
        .copied()
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let prior = cursor.clone();
    let mut next = prior.clone();
    let result = resume_bound_selected(engine, meta, &mut next, selected);
    let outcome = result.unwrap_or_else(faulted);
    if matches!(
        outcome,
        MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
    ) {
        engine.in_flight = Some(prior);
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

fn resume_bound_selected(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    cursor: &mut InFlightAction,
    selected: crate::PendingReplacementOption,
) -> Result<MagicOutcome, EngineFault> {
    let object = cursor
        .subject
        .object_opt()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    cursor.select_replacement(Some(selected), None)?;
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let (after, proposal) = next_proposal(engine, object, evaluation)?;
    let result = proposal.result;
    match settled(
        engine,
        evaluation,
        proposal,
        &cursor.rule_replacement_selections,
    )? {
        Settled::Ask(question) => {
            let (chooser, stage) = question.stage(engine)?;
            engine.in_flight = Some(cursor.clone());
            Ok(super::choice::continue_choice(
                engine,
                chooser,
                stage,
                evaluation.clone(),
                true,
            ))
        }
        Settled::Done(destruction) => {
            let (plan, receipt) = destruction_plan(engine, object, &after, destruction, result)?;
            engine.in_flight = Some(cursor.clone());
            Ok(super::run(
                engine,
                meta,
                object,
                after,
                Some(super::Prefix::FinishDestruction { plan, receipt }),
            ))
        }
    }
}

fn destruction_plan(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
    destruction: crate::game::resolve::DestructionPlan,
    result: Option<u16>,
) -> Result<(crate::game::command::BoundaryPlan, Option<Receipt>), EngineFault> {
    let context = Context::load(view.rules_query(), object)?;
    let mut plan = context.plan_evaluation(view, object, evaluation, Vec::new(), false)?;
    let receipt = result.map(|result| Receipt {
        result,
        requested: destruction
            .requests
            .iter()
            .filter(|request| request.reason == ZoneMoveReason::Ordinary)
            .map(|request| request.object)
            .collect(),
    });
    plan.before.extend(destruction.mutations);
    if !destruction.requests.is_empty() {
        plan.before_zone_change_batches.push(destruction.requests);
    }
    Ok((plan, receipt))
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    answer: ObjectId,
    cursor: &InFlightAction,
) -> MagicOutcome {
    use crate::game::command::faulted;
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !candidates.contains(&answer) {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    let mut chosen = chosen.clone();
    chosen.push(answer);
    let evaluation = cursor
        .evaluation
        .as_ref()
        .expect("validated destruction cursor");
    let (after, proposal) = match next_proposal(engine, object, evaluation) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor.clone());
    match plan(
        engine,
        proposal.selection,
        proposal.regeneration_allowed,
        &chosen,
    ) {
        Err(error) => {
            let (chooser, candidates) = match offered(engine, error) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            };
            super::choice::continue_choice(
                engine,
                chooser,
                InFlightStage::ObjectChoice { candidates, chosen },
                evaluation.clone(),
                true,
            )
        }
        Ok(destruction) => {
            if let Some((damage, payment)) = proposal.controller_payments {
                return crate::game::destruction_payment::begin_after_replacements(
                    engine,
                    meta,
                    object,
                    damage,
                    payment,
                    destruction,
                );
            }
            let (plan, receipt) =
                match destruction_plan(engine, object, &after, destruction, proposal.result) {
                    Ok(plan) => plan,
                    Err(error) => return faulted(error),
                };
            super::run(
                engine,
                meta,
                object,
                after,
                Some(super::Prefix::FinishDestruction { plan, receipt }),
            )
        }
    }
}

/// Recover the input cursor by dry evaluation of public, value-free prefixes.
/// The exporter additionally compares the complete recovered VM to its native
/// cursor; no historical mutable value may be substituted from current state.
pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    answers: &[ObjectId],
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_inputs(engine, object, answers).map(|(input, _)| input)
}

fn rebuild_inputs(
    engine: &MagicEngine,
    object: ObjectId,
    answers: &[ObjectId],
) -> Result<(ProgramEvaluation, ProgramEvaluation), EngineFault> {
    rebuild_inputs_matching(engine, object, |_, proposal| {
        matches!(
            plan(
                engine,
                proposal.selection,
                proposal.regeneration_allowed,
                answers
            ),
            Err(PlanError::Choice { .. })
        )
    })
}

pub(in crate::game) fn rebuild_bound_inputs(
    engine: &MagicEngine,
    object: ObjectId,
    answers: &[RuleReplacementSelection],
) -> Result<(ProgramEvaluation, ProgramEvaluation), EngineFault> {
    rebuild_inputs_matching(engine, object, |evaluation, proposal| {
        matches!(
            settled(engine, evaluation, proposal, answers),
            Ok(Settled::Ask(_))
        )
    })
}

fn rebuild_inputs_matching(
    engine: &MagicEngine,
    object: ObjectId,
    pending: impl Fn(&ProgramEvaluation, Proposal) -> bool,
) -> Result<(ProgramEvaluation, ProgramEvaluation), EngineFault> {
    let query = engine.rules_query();
    let context = Context::load(query, object)?;
    let mut evaluation = context.new_evaluation(query)?;
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ProposeEventWithResult {
                kind: vizier_rules::ProposalKind::DestroyObjects,
                ..
            }
        )
    }) && ![
        vizier_rules::ActionKind::DestroyObject,
        vizier_rules::ActionKind::DestroyObjects,
        vizier_rules::ActionKind::PayOrTakeDamageForDestroyedObjects,
    ]
    .iter()
    .any(|kind| {
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(*kind))
    }) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    for _ in 0..program.operations.len() {
        let before = evaluation.clone();
        let chunk = context.resume(query, object, &mut evaluation, u64::MAX)?;
        if proposal(&chunk.effects).is_some_and(|proposal| pending(&evaluation, proposal)) {
            let input =
                replay_action_inputs(query, &context, object, program, &before, &evaluation)
                    .unwrap_or(before);
            return Ok((input, evaluation));
        }
        if chunk.complete || chunk.fizzled || !chunk.effects.is_empty() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

fn replay_action_inputs(
    query: crate::game::query::RulesQuery<'_>,
    context: &Context<'_>,
    object: ObjectId,
    program: &vizier_rules::Program,
    before: &ProgramEvaluation,
    after: &ProgramEvaluation,
) -> Option<ProgramEvaluation> {
    use crate::game::evaluator::sequence::{Stop, block_at};
    use vizier_rules::{ActionKind, Operation, ProposalKind};
    let cursor = &after.continuation.cursor;
    let (path, next) = cursor
        .frames
        .last()
        .map_or((&[][..], cursor.root_next), |frame| {
            (frame.path.as_slice(), frame.next)
        });
    let block = block_at(&program.operations, path).ok()?;
    let operation = block.get(usize::try_from(next.checked_sub(1)?).ok()?)?;
    if !matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject
                | ActionKind::DestroyObjects
                | ActionKind::PayOrTakeDamageForDestroyedObjects,
            ..
        } | Operation::ProposeEventWithResult {
            kind: ProposalKind::DestroyObjects,
            ..
        }
    ) {
        return None;
    }
    let cost =
        vizier_rules::work_price::operation(query.pack.ruleset().native_registry(), operation)
            .ok()?;
    let prefix = before
        .continuation
        .state
        .remaining_work
        .checked_sub(after.continuation.state.remaining_work)?
        .checked_sub(cost)?;
    let mut input = before.clone();
    let chunk = context.resume(query, object, &mut input, prefix).ok()?;
    (chunk.effects.is_empty() && matches!(chunk.stop, Stop::Work { required } if required == cost))
        .then_some(input)
}
