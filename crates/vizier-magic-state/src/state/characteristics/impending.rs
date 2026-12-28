//! CR 702.176a: a permanent whose impending cost was paid is not a creature
//! while it has a time counter. The paid cost stays in the cast method of its
//! face, which no copy takes. The work is constant.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{CurrentCharacteristics, MagicState, ObjectRole, RuleTag};
use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

/// The cast method of a spell that was cast for its impending cost.
pub const IMPENDING_CAST: RuleTag = RuleTag(702_176);

pub(super) fn apply(
    state: &MagicState,
    object: ObjectId,
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    let Some(value) = state.objects().get(object) else {
        return;
    };
    if !matches!(value.role, ObjectRole::Permanent(_))
        || value
            .representation
            .card_like()
            .is_none_or(|card| card.face.cast_method != Some(IMPENDING_CAST))
        || value
            .counters
            .get(&crate::counter_kind::TIME_COUNTER)
            .is_none_or(|count| count.get() <= 0)
    {
        return;
    }
    super::reconfigure::remove_creature(catalog, current);
}
