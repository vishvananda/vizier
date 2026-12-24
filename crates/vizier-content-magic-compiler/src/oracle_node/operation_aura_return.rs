use oracle_ir_grammar::model::ir;

/// Lower individual operands for the deployed Aura return procedure.
pub(in super::super) fn aura_return_fact(
    operation: &ir::Operation,
    result: u32,
) -> Option<super::super::bindings::AuraReturnFact> {
    use super::super::bindings::AuraReturnFact as Fact;
    if let ir::Operation::ChooseObjects {
        player: ir::PlayerRef::ControllerOf(host),
        objects,
        count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
        constraints,
    } = operation
        && matches!(host.as_ref(), ir::ObjectRef::EventSubject)
        && constraints.is_empty()
        && super::super::objects::enchantable_creatures(objects)
    {
        return Some(Fact::Choose(result));
    }
    if let ir::Operation::NotePlayerFor {
        object,
        player: ir::PlayerRef::ControllerOf(host),
    } = operation
        && matches!(host.as_ref(), ir::ObjectRef::EventSubject)
    {
        return Some(Fact::NoteController(
            super::super::objects::battlefield_arrival(object)?,
        ));
    }
    super::super::movement::aura_return_fact(operation, result)
        .or_else(|| super::super::continuous::aura_return_fact(operation))
}
