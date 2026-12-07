use super::RulesQuery;
use crate::state::{ObjectReference, ObjectRole, TargetRef};

pub(in crate::game) fn matches_target(
    engine: RulesQuery<'_>,
    target: &TargetRef,
    source: &ObjectReference,
) -> bool {
    let TargetRef::Object(object) = target else {
        return false;
    };
    let Some(ObjectRole::Permanent(_)) = engine.object(*object).map(|value| &value.role) else {
        return false;
    };
    let Some(creature_type) = engine.pack.creature_type() else {
        return false;
    };
    let Some(aura_type) = engine.pack.catalog().registries.subtypes.id_for("Aura") else {
        return false;
    };
    engine
        .current_characteristics(*object)
        .is_ok_and(|current| current.type_line.card_types.contains(&creature_type))
        && engine.attachments(*object).into_iter().any(|attachment| {
            *source != ObjectReference::Live(attachment)
                && engine
                    .current_characteristics(attachment)
                    .is_ok_and(|current| current.type_line.subtypes.contains(&aura_type))
        })
}
