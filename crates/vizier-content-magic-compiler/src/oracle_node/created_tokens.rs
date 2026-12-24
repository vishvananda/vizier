use super::{
    Capability, Lowered, Lowering, MAXIMUM_BOUNDED_ITEMS, NodeCapability, Objects, Operation,
    RegionKind, Scope, SelectorKind, ValueType, ir, movement,
};
pub(super) fn select(lowering: &mut Lowering, scope: &mut Scope) -> Lowered<Objects> {
    let source = if scope.bindings.source_departed() {
        scope.bindings.departed_subject(&mut scope.emitter)
    } else {
        scope.source_object()
    }
    .ok_or_else(|| {
        lowering.refuse(
            "ObjectRef",
            &ir::ObjectRef::Source,
            NodeCapability::Engine("no record of the creation source of this token"),
        )
    })?;
    if scope.bindings.source_departed()
        && scope
            .emitter
            .capture_available(super::super::emit::EXPLICIT_SOURCE.tag)
    {
        scope.emitter.capture_source(source);
    }
    let battlefield = movement::resolve_region(scope, RegionKind::Battlefield, None);
    let candidates = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: candidates,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![battlefield],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    let created = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out: created,
        selector: SelectorKind::ObjectsInSetCreatedByObject,
        inputs: vec![candidates, source],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    Ok(Objects::Set(created, MAXIMUM_BOUNDED_ITEMS))
}
