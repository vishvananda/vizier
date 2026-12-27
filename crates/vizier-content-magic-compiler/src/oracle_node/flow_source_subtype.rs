use super::super::vocabulary;
use super::{
    Capability, Lowered, Lowering, NodeCapability, Operation, QueryKind, Resolution, Scope,
    SelectorKind, ValueType, branch, ir,
};

pub(super) fn guard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Lowered<bool> {
    // A live source can be selected by subtype before executing the then
    // branch. Validation prevents a departed source from entering the
    // branch; this is equivalent only when there is no otherwise instruction.
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ir::ObjectFilter::Subtype(subtype),
    } = condition
        && scope.resolution == Resolution::Activated
        && !scope.bindings.announces()
        && otherwise.instructions.is_empty()
        && matches!(
            then.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::CreateContinuousEffect { .. },
                ..
            }]
        )
        && !scope.source_subtype_guard
    {
        let name = vocabulary::permanent_subtype_name(subtype).ok_or_else(|| {
            lowering.refuse("SubType", subtype, vocabulary::unnamed_subtype(subtype))
        })?;
        let target = scope.source().ok_or_else(|| {
            lowering.refuse(
                "ObjectRef",
                &ir::ObjectRef::Source,
                NodeCapability::Engine("effect on a source that left"),
            )
        })?;
        let source = scope.emitter.register(ValueType::Object);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: source,
            kind: QueryKind::TargetObject,
            inputs: vec![target],
        });
        let set = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::AsObjectSet {
            out: set,
            input: source,
        });
        let subtype = scope.emitter.register(ValueType::Subtype);
        scope.emitter.push(Operation::ConstSubtype {
            out: subtype,
            value: name.to_owned(),
        });
        let matching = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out: matching,
            selector: SelectorKind::ObjectsInSetWithSubtype,
            inputs: vec![set, subtype],
            maximum: 1,
        });
        scope.source_subtype_guard = true;
        let result = branch(lowering, scope, "then", then);
        let consumed = !std::mem::take(&mut scope.source_subtype_guard);
        let operations = result?;
        if !consumed {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("effect on the subtypes of this source"),
            ));
        }
        let item = scope.emitter.register(ValueType::Object);
        scope.emitter.push(Operation::ForEach {
            collection: matching,
            item,
            maximum: 1,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations,
        });
        return Ok(true);
    }
    Ok(false)
}
