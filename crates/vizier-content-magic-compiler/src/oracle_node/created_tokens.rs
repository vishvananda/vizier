use super::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Objects, Operation, RegionKind, Scope, SelectorKind,
    ValueType, movement,
};

/// The tokens on the battlefield that the source of the ability made.
pub(super) fn select(scope: &mut Scope) -> Objects {
    // The relation is to the incarnation that had the ability, whether it
    // is still there or has left (rules 607.2a and 113.7a). A frame that
    // binds no source for its event still has one.
    let departed = if scope.bindings.source_departed() {
        scope.bindings.departed_subject(&mut scope.emitter)
    } else {
        None
    };
    if let Some(source) = departed
        && scope
            .emitter
            .capture_available(super::super::emit::EXPLICIT_SOURCE.tag)
    {
        scope.emitter.capture_source(source);
    }
    let source = departed
        .or_else(|| scope.source_object())
        .unwrap_or_else(|| scope.bindings.creating_source(&mut scope.emitter));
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
    Objects::Set(created, MAXIMUM_BOUNDED_ITEMS)
}
