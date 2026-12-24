//! Retain evaluated prevention operands while the controller chooses a source.

use super::{Step, context::Context};
use crate::game::command::faulted;
use crate::game::evaluator::ProgramEffect;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE, CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE, CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE,
    CauseRef, EvaluationRequest, MagicEventKind, ProgramEvaluation, RulesSource,
    SourceChoiceInstruction, TargetRef, TypedValue,
};
use vizier_core::ObjectId;

#[path = "resolution_evaluation_source_candidates.rs"]
mod selection;

#[cfg(test)]
pub(in crate::game) use selection::tests::source_choices_include_referred_departed_incarnations_without_unrelated_history;

pub(super) fn evaluated_request(effects: &[ProgramEffect]) -> Option<SourceChoiceInstruction> {
    Some(match effects {
        [ProgramEffect::CreateChosenSourcePreventionShield { filter }] => {
            SourceChoiceInstruction::Prevention(*filter)
        }
        [ProgramEffect::CreateChosenSourceObjectPreventionShield { .. }] => {
            SourceChoiceInstruction::Prevention(crate::state::ChosenSourceFilter::Any)
        }
        [
            ProgramEffect::CreateChosenSourceDamageRedirection {
                target: TargetRef::Object(target),
            },
        ] => SourceChoiceInstruction::Redirection(*target),
        [
            ProgramEffect::PreventChosenSourceDamageToTarget {
                target: TargetRef::Object(_),
            },
        ] => SourceChoiceInstruction::Prevention(crate::state::ChosenSourceFilter::Any),
        [ProgramEffect::CreateChosenSourcePreventionAndLifeShield] => {
            SourceChoiceInstruction::GainLife
        }
        [ProgramEffect::ChosenSourceDamageHalfPrevention] => {
            SourceChoiceInstruction::HalfPrevention
        }
        [ProgramEffect::CreateChosenSourceDamageReflection] => SourceChoiceInstruction::Reflection,
        [ProgramEffect::ChooseDamageSource { filter }] => SourceChoiceInstruction::Bind(*filter),
        [ProgramEffect::CreateChosenUnblockedCombatPreventionShield { unprevented }] => {
            SourceChoiceInstruction::UnblockedCombat {
                unprevented: *unprevented,
            }
        }
        _ => return None,
    })
}

pub(super) fn validate_instruction(request: SourceChoiceInstruction) -> Result<(), EngineFault> {
    if request.is_valid() {
        Ok(())
    } else {
        Err(EngineFault::InvalidInFlightCursor)
    }
}

fn instruction(cursor: &InFlightAction) -> Option<SourceChoiceInstruction> {
    match cursor.evaluation.as_ref()?.requests.front()? {
        EvaluationRequest::SourceChoice(request) => Some(*request),
        _ => None,
    }
}

pub(in crate::game) fn prompt(engine: &MagicEngine) -> String {
    use crate::state::ChosenSourceFilter;

    if let Some(
        SourceChoiceInstruction::Prevention(ChosenSourceFilter::Color(mask))
        | SourceChoiceInstruction::Bind(ChosenSourceFilter::Color(mask)),
    ) = engine.in_flight.as_ref().and_then(instruction)
        && let Some(color) = vizier_content_magic::ManaColor::from_runtime_bit(mask)
    {
        let color = format!("{color:?}").to_ascii_lowercase();
        return format!("Choose a {color} source of damage");
    }
    "Choose a source of damage".to_owned()
}

pub(in crate::game) fn current_candidates(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Vec<ObjectId>> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject != InFlightSubject::ResolutionAbility(object)
        || !engine.rules_query().is_resolving_object(object)
    {
        return None;
    }
    Context::load(engine.rules_query(), object).ok()?;
    Some(selection::candidates(engine, instruction(cursor)?))
}

pub(in crate::game) fn source_reference(
    engine: &MagicEngine,
    selected: ObjectId,
) -> Option<crate::state::ObjectReference> {
    selection::reference(engine, selected)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: SourceChoiceInstruction,
) -> Result<(), EngineFault> {
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let context = Context::load(engine.rules_query(), cursor.subject.object())?;
    if !chosen.is_empty()
        || candidates.is_empty()
        || context.controller() != cursor.decision_player
        || *candidates != selection::candidates(engine, request)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: SourceChoiceInstruction,
) -> Result<Step, EngineFault> {
    let candidates = selection::candidates(view, request);
    let decision = if candidates.is_empty() {
        if let SourceChoiceInstruction::Bind(_) = request {
            capture(evaluation, Vec::new());
        }
        evaluation.requests.pop_front();
        None
    } else {
        Some((
            context.controller(),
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
    selected: ObjectId,
    cursor: &InFlightAction,
) -> MagicOutcome {
    let Some(request) = instruction(cursor) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let context = match Context::load(engine.rules_query(), object) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    if !selection::candidates(engine, request).contains(&selected) {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let event = if let SourceChoiceInstruction::Bind(_) = request {
        let Some(source) = selection::reference(engine, selected) else {
            return faulted(EngineFault::InvalidInFlightChoices);
        };
        capture(&mut evaluation, vec![source]);
        None
    } else {
        match mutation(engine, object, &context, request, selected, &evaluation) {
            Ok(event) => Some(event),
            Err(error) => return faulted(error),
        }
    };
    evaluation.requests.pop_front();
    engine.in_flight = Some(cursor.clone());
    let mut plan = super::resolution_prefix(engine, object);
    plan.before.extend(event);
    super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    )
}

fn capture(evaluation: &mut ProgramEvaluation, sources: Vec<crate::state::ObjectReference>) {
    evaluation.continuation.state.captures.insert(
        vizier_rules::CHOSEN_DAMAGE_SOURCE_CAPTURE,
        crate::state::EvaluationValue::ObjectSet(sources),
    );
}

fn mutation(
    engine: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
    request: SourceChoiceInstruction,
    selected: ObjectId,
    evaluation: &ProgramEvaluation,
) -> Result<MagicEventKind, EngineFault> {
    let effect = engine
        .state
        .effects()
        .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?
        .into_iter()
        .next()
        .ok_or(EngineFault::EffectIdentity)?;
    let source = RulesSource::Object(context.source(engine.rules_query(), object)?);
    let selected =
        selection::reference(engine, selected).ok_or(EngineFault::InvalidInFlightChoices)?;
    if let SourceChoiceInstruction::Prevention(crate::state::ChosenSourceFilter::Any) = request
        && engine
            .pack
            .catalog()
            .program(context.program())
            .is_some_and(vizier_content_magic::is_chosen_source_damage_prevention_to_target)
    {
        let Context::Ability(ability) = context else {
            return Err(EngineFault::ProgramEvaluation);
        };
        let mut targets = ability.choices.targets();
        let Some(TargetRef::Object(target)) = targets.next() else {
            return Err(EngineFault::ProgramEvaluation);
        };
        if targets.next().is_some() {
            return Err(EngineFault::ProgramEvaluation);
        }
        return Ok(crate::game::prevention::chosen_source_shield_event(
            engine,
            effect,
            source,
            context.controller(),
            context.program(),
            crate::game::prevention::ChosenSourceShield {
                source: selected,
                predicate: crate::state::CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE,
                extra: Some(TypedValue::Object(crate::state::ObjectReference::Live(
                    *target,
                ))),
                filter: crate::state::ChosenSourceFilter::Any,
            },
        ));
    }
    if let SourceChoiceInstruction::Redirection(target) = request
        && engine
            .pack
            .catalog()
            .program(context.program())
            .is_some_and(vizier_content_magic::is_chosen_source_damage_redirection_to_target)
    {
        return Ok(
            crate::game::prevention::chosen_source_redirection_to_target_event(
                engine,
                effect,
                source,
                context.controller(),
                context.program(),
                selected,
                target,
            ),
        );
    }
    if let SourceChoiceInstruction::Redirection(target) = request {
        return Ok(crate::game::prevention::chosen_source_redirection_event(
            engine,
            effect,
            source,
            context.controller(),
            context.program(),
            selected,
            target,
        ));
    }
    let filter = match request {
        SourceChoiceInstruction::Prevention(filter) => filter,
        SourceChoiceInstruction::HalfPrevention
        | SourceChoiceInstruction::Redirection(_)
        | SourceChoiceInstruction::GainLife
        | SourceChoiceInstruction::Reflection
        | SourceChoiceInstruction::UnblockedCombat { .. } => crate::state::ChosenSourceFilter::Any,
        SourceChoiceInstruction::Bind(_) => return Err(EngineFault::InvalidInFlightCursor),
    };
    let (predicate, extra) = match request {
        SourceChoiceInstruction::Prevention(_) => (CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE, None),
        SourceChoiceInstruction::HalfPrevention => {
            (CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE, None)
        }
        SourceChoiceInstruction::GainLife => {
            (CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE, None)
        }
        SourceChoiceInstruction::Reflection => (CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE, None),
        SourceChoiceInstruction::UnblockedCombat { unprevented } => (
            CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE,
            Some(TypedValue::Integer(vizier_core::CheckedI64::new(
                unprevented,
            ))),
        ),
        SourceChoiceInstruction::Redirection(_) | SourceChoiceInstruction::Bind(_) => {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    };
    let (predicate, extra) =
        if let Some(protected) = protected_object(engine, context.program(), evaluation)? {
            (
                crate::state::CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE,
                Some(TypedValue::Object(protected)),
            )
        } else {
            (predicate, extra)
        };
    Ok(crate::game::prevention::chosen_source_shield_event(
        engine,
        effect,
        source,
        context.controller(),
        context.program(),
        crate::game::prevention::ChosenSourceShield {
            source: selected,
            predicate,
            extra,
            filter,
        },
    ))
}

// The action's typed target operand is retained by the existing checkpointable
// interpreter while its source-choice request is pending.
fn protected_object(
    engine: &MagicEngine,
    program: vizier_content_magic::ProgramId,
    evaluation: &ProgramEvaluation,
) -> Result<Option<crate::state::ObjectReference>, EngineFault> {
    let program = engine
        .pack
        .catalog()
        .program(program)
        .ok_or(EngineFault::AbilityProgram)?;
    let operand = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ShieldObjectFromChosenSource,
                inputs,
                ..
            } => inputs.first(),
            _ => None,
        });
    let Some(operand) = operand else {
        return Ok(None);
    };
    let value = evaluation
        .continuation
        .registers
        .values
        .get(usize::from(operand.index))
        .and_then(Option::as_ref);
    match value {
        Some(crate::state::EvaluationValue::Target(TargetRef::Object(object))) => {
            let mut reference = crate::state::ObjectReference::Live(*object);
            engine
                .rules_query()
                .resume_information_reference(&mut reference)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            Ok(Some(reference))
        }
        _ => Err(EngineFault::InvalidInFlightCursor),
    }
}
