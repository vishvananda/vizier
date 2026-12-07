use vizier_rules::{
    ActionKind, DurationKind, ObjectRelationKind, Operation, Program, ProgramKind, QueryKind,
    SelectorKind, ValueType,
};

pub(super) fn current(program: &Program) -> bool {
    program.version == vizier_rules::IR_VERSION
        && program.continuation_version == vizier_rules::CONTINUATION_VERSION
}

pub(super) fn amount(program: &Program) -> Option<i64> {
    let [source, ability] = program.parameters.as_slice() else {
        return None;
    };
    if !current(program)
        || program.kind != ProgramKind::Resolution
        || source.value_type != ValueType::Object
        || ability.value_type != ValueType::Ability
        || program.captures != super::CAPTURES
    {
        return None;
    }
    let [
        Operation::ConstInt {
            out: relation,
            value: relation_value,
        },
        Operation::Select {
            out: blockers,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs: selection_inputs,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Query {
            out: blocker_count,
            kind: QueryKind::ObjectSetSize,
            inputs: count_inputs,
        },
        Operation::ConstInt {
            out: first,
            value: 1,
        },
        Operation::CheckedSubtractFloorZero {
            out: beyond_first,
            left: counted,
            right: subtracted,
        },
        Operation::ConstInt {
            out: modification,
            value: amount,
        },
        Operation::CheckedMultiply {
            out: delta,
            left: multiplicand,
            right: multiplier,
        },
        Operation::Capture {
            capture_tag: 0,
            value: captured_source,
        },
        Operation::Capture {
            capture_tag: 1,
            value: captured_power,
        },
        Operation::Capture {
            capture_tag: 2,
            value: captured_toughness,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: effect_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if *relation_value != ObjectRelationKind::CombatOpponent.runtime_tag()
        || selection_inputs.as_slice() != [*source, *relation]
        || count_inputs.as_slice() != [*blockers]
        || counted != blocker_count
        || subtracted != first
        || multiplicand != beyond_first
        || multiplier != modification
        || captured_source != source
        || captured_power != delta
        || captured_toughness != delta
        || effect_inputs.as_slice() != [*ability, *duration]
        || blockers.value_type != ValueType::ObjectSet
        || duration.value_type != ValueType::Duration
        || [
            relation,
            blocker_count,
            first,
            beyond_first,
            modification,
            delta,
        ]
        .iter()
        .any(|register| register.value_type != ValueType::Int)
    {
        return None;
    }
    (*amount > 0).then_some(*amount)
}
