use super::ir;

/// Lower one action of a per-point damage replacement to its typed fact.
pub(in crate::oracle_node) fn point_replacement_fact(
    lowering: &mut super::super::context::Lowering,
    operation: &ir::Operation,
) -> Option<super::super::bindings::PointReplacementFact> {
    use super::super::bindings::PointReplacementFact;
    if matches!(
        operation,
        ir::Operation::ModifyEvent {
            change: ir::EventChange::PreventDamage(ir::DamagePrevention::All)
        }
    ) {
        return Some(PointReplacementFact::PreventPoint);
    }
    let ir::Operation::RemoveCounters { removals } = operation else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            kind: Some(kind),
            amount: ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(1))),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    Some(PointReplacementFact::RemoveSourceCounter(
        super::super::vocabulary::counter_kind(lowering, kind).ok()?,
    ))
}
