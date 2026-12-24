use super::{ir, vocabulary};

pub(in super::super) fn source_charge_counter(operation: &ir::Operation) -> bool {
    let ir::Operation::PutCounters { placements } = operation else {
        return false;
    };
    let [placement] = placements.as_slice() else {
        return false;
    };
    placement.selection.is_none()
        && matches!(placement.amount, ir::Expr::Constant(1))
        && matches!(
            placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && vocabulary::resolved_counter(&placement.kind) == Some(crate::CounterKind::Charge)
}
