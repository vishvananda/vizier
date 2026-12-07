use vizier_core::ObjectId;

use super::MagicEngine;

pub(super) fn attached_object_is_white(engine: &MagicEngine, source: ObjectId) -> Option<i64> {
    let query = engine.rules_query();
    let attached = query.attached_object(source)?;
    let current = query.current_characteristics_shared(attached).ok()?;
    Some(i64::from(
        current
            .colors
            .contains(vizier_content_magic::ManaColor::White),
    ))
}
