//! A trigger condition that tests its source with the shared predicate.
use vizier_rules::{Operation, Program, ProgramKind, QueryKind, Register, SelectorKind, ValueType};

/// Whether the condition reads the characteristics or the identity of its
/// source parameter, or reads the permanent that the source enchants.
#[must_use]
pub fn tests_source_object(program: &Program) -> bool {
    let [source, controller] = program.parameters.as_slice() else {
        return false;
    };
    program.kind == ProgramKind::TriggerCondition
        && source.value_type == ValueType::Object
        && controller.value_type == ValueType::Player
        && reads_object(&program.operations, *source)
}

/// Whether the condition names a source parameter that it never reads, as "if
/// you control your commander" does. It then holds or fails whatever became
/// of the source.
#[must_use]
pub fn ignores_source_object(program: &Program) -> bool {
    let [source, controller] = program.parameters.as_slice() else {
        return false;
    };
    program.kind == ProgramKind::TriggerCondition
        && source.value_type == ValueType::Object
        && controller.value_type == ValueType::Player
        && !vizier_rules::register_flow::live_at_start(&program.operations)
            .contains_key(&source.index)
}

fn reads_object(operations: &[Operation], source: Register) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::AsObjectSet { .. } => true,
        Operation::SelectMatching { inputs, .. } | Operation::CountMoves { inputs, .. } => {
            inputs.contains(&source)
        }
        // Last known information also answers the numbers and the counters,
        // and keeps the record of the cards that the object exiled (rule
        // 607.2a).
        Operation::Select {
            selector: SelectorKind::ObjectsExiledWithObject,
            inputs,
            ..
        }
        | Operation::Query {
            kind:
                QueryKind::ObjectPower
                | QueryKind::ObjectToughness
                | QueryKind::ObjectManaValue
                | QueryKind::ObjectReferenceCounterCount,
            inputs,
            ..
        } => inputs.contains(&source),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => reads_object(then_operations, source) || reads_object(else_operations, source),
        Operation::ForEach { operations, .. } => reads_object(operations, source),
        _ => false,
    })
}
