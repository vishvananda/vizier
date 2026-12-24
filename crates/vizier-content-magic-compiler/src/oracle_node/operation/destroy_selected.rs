use super::{ActionKind, Capability, Operation, ProposalKind, Scope, ValueType, apply, objects};
pub(super) fn emit(
    scope: &mut Scope,
    objects: &objects::Objects,
    regeneration: bool,
    result: Option<u32>,
) {
    let allowed = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: allowed,
        value: regeneration,
    });
    match *objects {
        objects::Objects::One(object) => {
            scope.emitter.mark_departure(object);
            apply(scope, ActionKind::DestroyObject, vec![object, allowed], 1);
        }
        objects::Objects::Set(objects, maximum) => {
            if let Some(result) = result {
                let out = scope.emitter.register(ValueType::ObjectSet);
                scope.emitter.require(Capability::ZoneMoveProposal);
                scope.emitter.push(Operation::ProposeEventWithResult {
                    out,
                    kind: ProposalKind::DestroyObjects,
                    inputs: vec![objects, allowed],
                });
                scope.destroyed = Some(super::super::bindings::DestroyedSet {
                    result,
                    objects: out,
                    maximum,
                });
            } else {
                apply(
                    scope,
                    ActionKind::DestroyObjects,
                    vec![objects, allowed],
                    maximum,
                );
            }
        }
    }
}
