use oracle_ir_grammar::model::ir;
/// Read the counter tested by a source's positive-counter condition.
pub(in super::super) fn positive_source_counter(
    lowering: &mut super::super::context::Lowering,
    condition: &ir::Condition,
) -> Option<crate::CounterKind> {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter:
            ir::ObjectFilter::Counters {
                kind: Some(kind),
                comparison: ir::Comparison::Greater,
                value: ir::Expr::Constant(0),
            },
    } = condition
    else {
        return None;
    };
    super::super::vocabulary::counter_kind(lowering, kind).ok()
}

/// Whether this instruction sacrifices the source when it has no counter of
/// one kind left. The engine reads that pair as one sacrifice after a counter
/// removal.
pub(in super::super) fn sacrifices_emptied_source(instruction: &ir::Instruction) -> bool {
    let ir::Instruction::If {
        condition:
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter:
                    ir::ObjectFilter::Counters {
                        comparison: ir::Comparison::Equal,
                        kind: Some(_),
                        value: ir::Expr::Constant(0),
                    },
            },
        then,
        otherwise,
    } = instruction
    else {
        return false;
    };
    otherwise.instructions.is_empty()
        && matches!(
            then.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::Sacrifice { .. },
                ..
            }]
        )
}
