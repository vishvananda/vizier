//! A counter payment precedes its guarded instructions in the existing cursor.
use super::evaluator::{EvaluationError, ProgramEffect, RuntimeQueries, RuntimeValue, sequence};
use vizier_rules::{ActionKind, Operation, Program, Ruleset, VerificationReport};

pub(super) fn has_tail(program: &Program) -> bool {
    vizier_content_magic::source_count_condition::decode_source_count_branch(program).is_some_and(
        |branch| {
            matches!(
                branch.prefix.last(),
                Some(Operation::ApplyAction {
                    kind: ActionKind::CounterTargetUnlessControllerPays,
                    ..
                })
            )
        },
    )
}

pub(super) fn prefix_effects(
    queries: &dyn RuntimeQueries,
    ruleset: &Ruleset,
    program: &Program,
    verification: VerificationReport,
    parameters: Vec<RuntimeValue>,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    let mut continuation = crate::state::EvaluationContinuation::new(
        program,
        parameters,
        verification.register_count,
        verification.worst_case_work,
    )?;
    let chunk = continuation.resume(
        queries,
        ruleset,
        program,
        sequence::Mode::SliceUntilEffect { work: u64::MAX },
    )?;
    Ok(chunk.effects)
}

/// Target legality before a committed counter can differ from its legality
/// afterward. Ignore that one historical bit only when the typed suffix
/// proves the target register is never read or written again; retain every
/// other register, request, cursor, capture and work-budget comparison.
pub(super) fn equivalent(
    engine: &super::MagicEngine,
    left: &crate::state::ProgramEvaluation,
    right: &crate::state::ProgramEvaluation,
) -> bool {
    let Some((program, _)) = engine.pack.verified_program(left.program) else {
        return false;
    };
    let Some(branch) =
        vizier_content_magic::source_count_condition::decode_source_count_branch(program)
    else {
        return false;
    };
    let Some(Operation::ApplyAction {
        kind: ActionKind::CounterTargetUnlessControllerPays,
        inputs,
        ..
    }) = branch.prefix.last()
    else {
        return false;
    };
    let Some(target) = inputs.first() else {
        return false;
    };
    if left.program != right.program
        || left.continuation.cursor.root_next as usize <= branch.prefix.len()
        || right.continuation.cursor.root_next as usize <= branch.prefix.len()
        || !program.operations[branch.prefix.len()..]
            .iter()
            .all(|op| independent_of(op, *target))
    {
        return false;
    }
    let canonical = |value: &crate::state::ProgramEvaluation| {
        let mut value = value.clone();
        value
            .continuation
            .state
            .invalid_registers
            .remove(&target.index);
        value
    };
    canonical(left) == canonical(right)
}

#[forbid(clippy::wildcard_enum_match_arm)]
fn independent_of(operation: &Operation, target: vizier_rules::Register) -> bool {
    match operation {
        Operation::ConstInt { out, .. } | Operation::ConstBool { out, .. } => *out != target,
        Operation::Query { out, inputs, .. } => *out != target && !inputs.contains(&target),
        Operation::ResolveRegion { out, owner, .. } => *out != target && *owner != Some(target),
        Operation::CompareInt {
            out, left, right, ..
        } => ![*out, *left, *right].contains(&target),
        Operation::If {
            condition,
            then_operations,
            else_operations,
        } => {
            *condition != target
                && then_operations
                    .iter()
                    .chain(else_operations)
                    .all(|op| independent_of(op, target))
        }
        Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop | ActionKind::ReorderRegionTop,
            inputs,
            ..
        } => !inputs.contains(&target),
        Operation::Return => true,
        Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::AsObjectSet { .. }
        | Operation::AsTarget { .. }
        | Operation::CheckedNegate { .. }
        | Operation::Select { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::Choose { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::CheckedDivide { .. }
        | Operation::ProposeEvent { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitRestriction { .. }
        | Operation::ApplyAction { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::ForEach { .. }
        | Operation::Simultaneous { .. }
        | Operation::Fail { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::{Register, ValueType};

    #[test]
    fn historical_target_legality_is_not_dead_when_a_suffix_reuses_it() {
        let target = Register::new(0, ValueType::Target);
        let source = Register::new(1, ValueType::Object);
        let out = Register::new(2, ValueType::Int);
        let safe = Operation::Query {
            out,
            kind: vizier_rules::QueryKind::ObjectCharacteristicCount,
            inputs: vec![source, out],
        };
        assert!(independent_of(&safe, target));
        for unsafe_operation in [
            Operation::Query {
                out,
                kind: vizier_rules::QueryKind::TargetManaValue,
                inputs: vec![target],
            },
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
        ] {
            assert!(!independent_of(&unsafe_operation, target));
            let nested = Operation::If {
                condition: Register::new(3, ValueType::Bool),
                then_operations: vec![],
                else_operations: vec![unsafe_operation],
            };
            assert!(!independent_of(&nested, target));
        }
    }
}
