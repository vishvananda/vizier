//! A creature is destroyed for damage from a source with deathtouch that it
//! was dealt since the last check of the state-based actions (rules 702.2b and
//! 704.5h). Each check ends by forgetting the records that it read, whatever
//! became of the permanent.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeSet;

use vizier_core::ObjectId;

use crate::state::{DamageState, MagicEventKind, MagicState, ObjectRole};

/// The record of one permanent that the check visits. A permanent without one
/// costs nothing more.
pub(super) fn record(state: &MagicState, object: ObjectId) -> Option<(ObjectId, DamageState)> {
    let ObjectRole::Permanent(permanent) = &state.objects().get(object)?.role else {
        return None;
    };
    (!permanent.damage.deathtouch_sources.is_empty()).then(|| (object, permanent.damage.clone()))
}

/// Append the changes that end the check. A permanent that departs, or whose
/// damage a replacement of its destruction removes, needs none.
pub(super) fn forget(
    recorded: Vec<(ObjectId, DamageState)>,
    departed: &BTreeSet<ObjectId>,
    mutations: &mut Vec<MagicEventKind>,
) {
    if recorded.is_empty() {
        return;
    }
    let changed = mutations
        .iter()
        .filter_map(|mutation| {
            if let MagicEventKind::DamageChanged { object, .. } = mutation {
                Some(*object)
            } else {
                None
            }
        })
        .collect::<BTreeSet<_>>();
    for (object, before) in recorded {
        if departed.contains(&object) || changed.contains(&object) {
            continue;
        }
        let mut after = before.clone();
        after.deathtouch_sources.clear();
        mutations.push(MagicEventKind::DamageChanged {
            object,
            before,
            after,
        });
    }
}

/// Whether a check found no action and only has records to forget. That is no
/// action that was performed, so no further check follows it.
pub(in crate::game) fn only_forgets(mutations: &[MagicEventKind]) -> bool {
    mutations.iter().all(|mutation| {
        matches!(mutation, MagicEventKind::DamageChanged { before, after, .. }
            if !before.deathtouch_sources.is_empty()
                && after.deathtouch_sources.is_empty()
                && after.marked == before.marked
                && after.last_marked_at == before.last_marked_at)
    })
}
