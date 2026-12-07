//! Leaf operations shared by draining and resumable evaluation.

use super::{
    EvaluationError, EvaluationState, ObjectReference, Operation, ProgramEffect, RegisterFile,
    Ruleset, RuntimeQueries, RuntimeValue, TargetRef, action, constant, evaluate_capture,
    evaluate_integer_operation, evaluate_native, evaluate_proposal, evaluate_query,
    evaluate_resolve_region, evaluate_result_proposal, evaluate_select, has_invalid_register,
    is_runtime_query, require, target_reference,
};

pub(super) fn evaluate_operation(
    queries: &dyn RuntimeQueries,
    ruleset: &Ruleset,
    operation: &Operation,
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
    effects: &mut Vec<ProgramEffect>,
) -> Result<bool, EvaluationError> {
    match operation {
        operation @ (Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }) => {
            constant::evaluate(operation, registers, &mut state.invalid_registers)?;
        }
        operation @ Operation::Capture { .. } => {
            evaluate_capture(operation, registers, state)?;
        }
        Operation::ValidateTarget {
            target,
            target_spec,
        } => {
            state.validated_targets.insert(target.index);
            let value = target_reference(registers, target.index)?;
            if !queries.target_is_legal(*target_spec, &value) {
                state.invalid_registers.insert(target.index);
            }
        }
        Operation::ProposeEvent { kind, inputs } => {
            let absent_source = *kind == vizier_rules::ProposalKind::Damage
                && state
                    .invalid_captures
                    .contains(&vizier_rules::DAMAGE_SOURCE_CAPTURE);
            if !absent_source && !has_invalid_register(inputs, &state.invalid_registers) {
                evaluate_proposal(queries, *kind, inputs, registers, effects)?;
            }
        }
        Operation::ProposeEventWithResult { out, kind, inputs } => {
            evaluate_result_proposal(*out, *kind, inputs, registers, state, effects)?;
        }
        Operation::NativeCall {
            operation_id,
            inputs,
            output: None,
            item_bound,
        } => {
            if !has_invalid_register(inputs, &state.invalid_registers) {
                evaluate_native(
                    *operation_id,
                    inputs,
                    *item_bound,
                    ruleset,
                    registers,
                    effects,
                )?;
            }
        }
        Operation::ApplyAction {
            kind,
            inputs,
            item_bound,
            ..
        } => {
            if !has_invalid_register(inputs, &state.invalid_registers) {
                action::continuous_capture::dispatch(
                    queries,
                    *kind,
                    inputs,
                    registers,
                    state,
                    *item_bound,
                    effects,
                )?;
            }
        }
        Operation::Return => return Ok(true),
        Operation::Fail { code } => return Err(EvaluationError::ExplicitFailure(*code)),
        Operation::LoadCapture { out, capture_tag } => {
            let value = state
                .captures
                .get(capture_tag)
                .cloned()
                .ok_or(EvaluationError::MissingRegister(out.index))?;
            if out.value_type != value.value_type() {
                return Err(EvaluationError::RegisterType {
                    register: out.index,
                    expected: out.value_type,
                    actual: value.value_type(),
                });
            }
            registers.insert(out.index, value);
            if state.invalid_captures.contains(capture_tag) {
                state.invalid_registers.insert(out.index);
            }
        }
        Operation::Query { out, kind, inputs } if is_runtime_query(*kind) => {
            evaluate_query(queries, *out, *kind, inputs, registers, state)?;
        }
        Operation::Query { .. } => {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        }
        operation @ Operation::ResolveRegion { .. } => {
            evaluate_resolve_region(queries, operation, registers, state)?;
        }
        operation @ Operation::Select { .. } => {
            evaluate_select(queries, operation, registers, state)?;
        }
        Operation::CalculateCost { .. } => {
            return Err(EvaluationError::UnsupportedOperation("CalculateCost"));
        }
        Operation::PayCost { .. } => {
            return Err(EvaluationError::UnsupportedOperation("PayCost"));
        }
        Operation::Choose { .. } => {
            evaluate_choice(operation, registers, effects, state)?;
        }
        Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::CheckedNegate { .. } => {
            evaluate_integer_operation(operation, registers, state)?;
        }
        Operation::AsTarget { out, input } if state.invalid_registers.contains(&input.index) => {
            state.invalid_registers.insert(out.index);
        }
        Operation::AsTarget { out, input } => {
            let target = match require(registers, input.index, input.value_type)? {
                RuntimeValue::Player(player) => TargetRef::Player(*player),
                RuntimeValue::Object(ObjectReference::Live(object)) => TargetRef::Object(*object),
                RuntimeValue::Object(ObjectReference::LastKnown(_)) => {
                    state.invalid_registers.insert(out.index);
                    return Ok(false);
                }
                value => {
                    return Err(EvaluationError::RegisterType {
                        register: input.index,
                        expected: input.value_type,
                        actual: value.value_type(),
                    });
                }
            };
            registers.insert(out.index, RuntimeValue::Target(target));
        }
        Operation::ReplaceDamage { .. } => {
            return Err(EvaluationError::UnsupportedOperation("ReplaceDamage"));
        }
        Operation::NativeCall {
            operation_id,
            output: Some(_),
            ..
        } => return Err(EvaluationError::UnsupportedNative(*operation_id)),
        Operation::If { .. }
        | Operation::ForEach { .. }
        | Operation::Simultaneous { .. }
        | Operation::ProposeZoneMoveThen { .. } => {
            unreachable!("control flow belongs to the sequence cursor");
        }
        Operation::EmitContribution { .. } => {
            return Err(EvaluationError::UnsupportedOperation("EmitContribution"));
        }
        Operation::EmitRestriction { .. } => {
            return Err(EvaluationError::UnsupportedOperation("EmitRestriction"));
        }
    }
    Ok(false)
}

fn evaluate_choice(
    operation: &Operation,
    registers: &mut RegisterFile,
    effects: &mut Vec<ProgramEffect>,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    let Operation::Choose {
        out,
        player,
        options,
        kind,
        maximum,
        ..
    } = operation
    else {
        unreachable!("scalar choice operation")
    };
    if has_invalid_register(&[*player, *options], &state.invalid_registers) {
        state.invalid_registers.insert(out.index);
    } else {
        let (domain, counter_source) = match require(
            registers,
            options.index,
            vizier_rules::ValueType::DecisionOptionSet,
        )? {
            RuntimeValue::DecisionOptions(domain) => (*domain, None),
            RuntimeValue::CounterKindOptions(Some(object)) => {
                (vizier_rules::ScalarChoiceKind::CounterKind, Some(*object))
            }
            RuntimeValue::CounterKindOptions(None)
                if *kind == vizier_rules::DecisionKind::CounterKind =>
            {
                state.invalid_registers.insert(out.index);
                return Ok(());
            }
            _ => return Err(EvaluationError::UnsupportedOperation("Choose")),
        };
        if domain.decision_kind() != *kind || *maximum != 1 || out.value_type != domain.value_type()
        {
            return Err(EvaluationError::UnsupportedOperation("Choose"));
        }
        let player = super::player_value(registers, player.index)?;
        registers.insert(out.index, RuntimeValue::PendingChoice(domain));
        effects.push(ProgramEffect::ValueChoice {
            player,
            domain,
            result: out.index,
            counter_source,
        });
    }
    Ok(())
}
