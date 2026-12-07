//! Suspend a typed damage proposal without reevaluating the instructions before it.

use vizier_core::ObjectId;
use vizier_rules::{ActionKind, Operation, ProposalKind, RegionKind};

use super::context::Context;
use super::{Choice, Step, run, stage_prepared};
use crate::game::command::{BoundaryPlan, faulted};
use crate::game::evaluator::sequence::Stop;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::prevention::{DamageOrderChoice, DamageResolution};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, DamageEvent, DamageInstruction, DamageInterception, EvaluationRequest,
    EvaluationValue, MagicEventKind, ProgramEvaluation,
};

pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(cursor.stage, InFlightStage::DamageOrder { .. })
            && matches!(
                cursor
                    .evaluation
                    .as_ref()
                    .and_then(|evaluation| evaluation.requests.front()),
                Some(EvaluationRequest::Damage(_))
            )
    })
}

/// Reconstruct the first damage proposal and its interception history.
/// The bounded target and amount prefix uses public spell inputs without replaying a mutation.
pub(in crate::game) fn rebuild_first_spell_request(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &[DamageInterception],
) -> Result<(DamageOrderChoice, ProgramEvaluation), EngineFault> {
    let invalid = EngineFault::InvalidInFlightCursor;
    let query = engine.rules_query();
    if engine.active_flow().stack.live_resolving() != Some(object) {
        return Err(invalid);
    }
    let context = Context::load(query, object)?;
    let Context::Spell { spell, .. } = &context else {
        return Err(invalid);
    };
    let (program, _) = engine
        .pack
        .verified_program(spell.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !spell.choices.splices.is_empty() {
        return Err(invalid);
    }
    let (prefix, returns_damage) = match program.operations.as_slice() {
        [
            Operation::ProposeEventWithResult {
                kind: ProposalKind::Damage,
                ..
            },
            ..,
        ] => (0, true),
        [
            Operation::ValidateTarget { .. },
            Operation::ConstInt { .. },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                ..
            },
            Operation::ResolveRegion {
                kind: RegionKind::Library,
                ..
            },
            Operation::ConstInt { .. },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                ..
            },
            Operation::Return,
        ] => (2, false),
        _ if vizier_content_magic::paid_creature_damage_draw::decode(program).is_some() => (
            vizier_content_magic::paid_creature_damage_draw::DAMAGE_PREFIX,
            false,
        ),
        _ => return Err(invalid),
    };
    let mut evaluation = context.new_evaluation(query)?;
    if evaluation.mode_ordinal.is_some() || evaluation.splice_ordinal.is_some() {
        return Err(invalid);
    }
    let mut next = || {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        context.resume(query, object, &mut evaluation, work)
    };
    for _ in 0..prefix {
        let chunk = next()?;
        if chunk.fizzled || chunk.complete || !chunk.effects.is_empty() {
            return Err(invalid);
        }
    }
    let chunk = next()?;
    if chunk.stop != Stop::Effect || chunk.fizzled {
        return Err(invalid);
    }
    let mut request = evaluated_request(&chunk.effects)
        .filter(|request| request.result.is_some() == returns_damage)
        .ok_or(invalid)?;
    let proposal = proposal(engine, object, &context, &evaluation, &request)?;
    let DamageResolution::Choice(choice) = query.damage_after_prevention(proposal, choices)? else {
        return Err(invalid);
    };
    if choice.choices != choices {
        return Err(invalid);
    }
    request.progress = Some(choice.progress.clone());
    evaluation
        .requests
        .push_back(EvaluationRequest::Damage(request));
    Ok((choice, evaluation))
}

pub(super) fn evaluated_request(
    effects: &[crate::game::evaluator::ProgramEffect],
) -> Option<DamageInstruction> {
    use crate::game::evaluator::ProgramEffect;
    if let [ProgramEffect::Proposal(crate::state::EvaluatedProposal::DamageBatch { recipients })] =
        effects
    {
        return Some(DamageInstruction {
            targets: recipients.clone(),
            result: None,
            progress: None,
        });
    }
    if let [
        ProgramEffect::DamageWithResult {
            target,
            amount,
            result,
        },
    ] = effects
    {
        return Some(DamageInstruction {
            targets: vec![(target.clone(), *amount)],
            result: Some(*result),
            progress: None,
        });
    }
    let targets = effects
        .iter()
        .map(|effect| match effect {
            ProgramEffect::Damage { target, amount } => Some((target.clone(), *amount)),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    (!targets.is_empty()).then_some(DamageInstruction {
        targets,
        result: None,
        progress: None,
    })
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &DamageInstruction,
) -> Result<Step, EngineFault> {
    let choices = view
        .in_flight
        .as_ref()
        .and_then(|cursor| match &cursor.stage {
            InFlightStage::DamageOrder { choices, .. } => Some(choices.as_slice()),
            _ => None,
        })
        .unwrap_or_default();
    let resolution = view.rules_query().damage_with_progress(
        proposal(view, object, context, evaluation, request)?,
        choices,
        request.progress.as_deref().cloned(),
    )?;
    let (plan, decision) = plan(view, object, evaluation, request, resolution)?;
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

fn damage_choice(value: DamageOrderChoice) -> Choice {
    (
        value.player,
        InFlightStage::DamageOrder {
            proposal: value.proposal,
            choices: value.choices,
            affected: value.affected,
            options: value.options,
        },
    )
}

fn plan(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    request: &DamageInstruction,
    resolution: DamageResolution,
) -> Result<(BoundaryPlan, Option<Choice>), EngineFault> {
    let mut plan = super::resolution_prefix(view, object);
    match resolution {
        DamageResolution::Complete { damage, mutations } => {
            if let Some(register) = request.result {
                let result = crate::game::damage_outcome::observe(
                    view,
                    &request.targets,
                    damage.as_ref(),
                    &mutations,
                )?;
                let value = evaluation
                    .continuation
                    .registers
                    .values
                    .get_mut(usize::from(register))
                    .ok_or(EngineFault::ProgramEvaluation)?;
                if *value != Some(EvaluationValue::DamageResult(register)) {
                    return Err(EngineFault::ProgramEvaluation);
                }
                *value = Some(EvaluationValue::ResolvedDamage(result));
            }
            evaluation.requests.pop_front();
            plan.before.extend(mutations);
            plan.before.extend(damage.map(MagicEventKind::DamageDealt));
            Ok((plan, None))
        }
        DamageResolution::Choice(value) => {
            let Some(EvaluationRequest::Damage(pending)) = evaluation.requests.front_mut() else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            pending.progress = Some(value.progress.clone());
            Ok((plan, Some(damage_choice(value))))
        }
    }
}

pub(super) fn validate_instruction(
    evaluation: &ProgramEvaluation,
    request: &DamageInstruction,
) -> Result<(), EngineFault> {
    if request.targets.is_empty()
        || request.targets.len() > usize::from(u16::MAX)
        || request
            .progress
            .as_ref()
            .is_some_and(|progress| !progress.is_valid())
        || request.result.is_some_and(|result| {
            evaluation
                .continuation
                .registers
                .values
                .get(usize::from(result))
                != Some(&Some(EvaluationValue::DamageResult(result)))
        })
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn validate(
    view: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
    request: &DamageInstruction,
) -> Result<(), EngineFault> {
    let InFlightStage::DamageOrder {
        proposal: proposed, ..
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let object = cursor.subject.object();
    let context = Context::load(view.rules_query(), object)?;
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if *proposed != proposal(view, object, &context, evaluation, request)?
        || request.progress.is_none()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

fn proposal(
    view: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
    evaluation: &ProgramEvaluation,
    request: &DamageInstruction,
) -> Result<DamageEvent, EngineFault> {
    let source = damage_source(view, object, context, evaluation)?;
    let mut recipients = Vec::new();
    for (target, amount) in &request.targets {
        recipients.extend(view.damage_recipient(target, *amount)?);
    }
    Ok(crate::game::trigger_damage::proposal(&source, recipients))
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
    let InFlightStage::DamageOrder { .. } = &cursor.stage else {
        return Some(faulted(EngineFault::InvalidInFlightCursor));
    };
    if !matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::Damage(_))
    ) {
        return Some(faulted(EngineFault::InvalidInFlightCursor));
    }
    Some(run(engine, meta, object, evaluation, None))
}

// Damage provenance is retained in the same typed continuation as the pending
// instruction, so prevention choices cannot fall back to the ability's source.
fn damage_source(
    view: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
    evaluation: &ProgramEvaluation,
) -> Result<crate::state::ObjectReference, EngineFault> {
    let program = view
        .rules_query()
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    match evaluation
        .continuation
        .state
        .captures
        .get(&vizier_rules::DAMAGE_SOURCE_CAPTURE)
    {
        Some(EvaluationValue::Object(source)) => Ok(source.clone()),
        None if !program
            .captures
            .iter()
            .any(|capture| capture.tag == vizier_rules::DAMAGE_SOURCE_CAPTURE) =>
        {
            context.source(view.rules_query(), object)
        }
        None | Some(_) => Err(EngineFault::InvalidResolutionEffect),
    }
}
