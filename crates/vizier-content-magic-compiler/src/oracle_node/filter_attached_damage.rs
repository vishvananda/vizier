//! Positive damage participation using the current host of a battlefield
//! replacement. Ordinary damage predicates retain their existing bindings.
use super::{
    Input, Inputs, Lowered, Lowering, NodeCapability, Operation, Scope, ValueType, ir, object_input,
};

pub(super) fn damage_source_input(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    source: &ir::ObjectRef,
    condition: &ir::Condition,
) -> Lowered<Input> {
    let attached_source = inputs.graveyard_exile_attached_damage
        && inputs.conjunctive
        && !inputs.negated
        && matches!(source, ir::ObjectRef::AttachedTo(attachment)
                    if matches!(attachment.as_ref(), ir::ObjectRef::Source))
        && matches!(
            super::super::turn_history::history_at_least_one(condition),
            Some(ir::EventSpec::Damage(ir::DamageEvent {
                source_kind: ir::ObjectKind::Permanent,
                ..
            }))
        );
    let input = if attached_source {
        let host = if let Some(host) = inputs.graveyard_exile_attached_source {
            host
        } else {
            let source = scope.source_object().ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    &ir::ObjectRef::Source,
                    NodeCapability::Binding("source of the graveyard replacement"),
                )
            })?;
            scope.emitter.require(vizier_rules::Capability::StateQuery);
            let host = scope.emitter.register(ValueType::Object);
            scope.emitter.push(Operation::Query {
                out: host,
                kind: vizier_rules::QueryKind::AttachedObject,
                inputs: vec![source],
            });
            inputs.graveyard_exile_attached_source = Some(host);
            host
        };
        Input::Register(host)
    } else {
        object_input(lowering, scope, inputs.reads.computed, source)?
    };
    Ok(input)
}
