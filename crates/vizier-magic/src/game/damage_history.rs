//! Whether a source dealt damage to an object this turn, as the state's
//! rules history records it (`turn_history`).

use super::query::RulesQuery;
use crate::state::{EffectKindId, ObjectReference, RuleTag};

// Creature damage was once recorded as a scheduled effect of this shape; a
// checkpoint written then may still carry one, which reads as nothing.
pub(super) const DAMAGE_HISTORY_RULE: RuleTag = RuleTag(120_003);
pub(super) const DAMAGE_HISTORY_OPERATION: EffectKindId = EffectKindId(4);

pub(super) fn matches(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    subject: &ObjectReference,
) -> bool {
    query.reference_object(source).is_some()
        && query.reference_object(subject).is_some()
        && super::turn_history::damaged_this_turn(query, Some(source), subject)
}

/// Whether a live object was dealt damage by any source during this turn.
pub(super) fn matches_any(query: RulesQuery<'_>, subject: &ObjectReference) -> bool {
    query.reference_object(subject).is_some()
        && super::turn_history::damaged_this_turn(query, None, subject)
}

pub(super) fn matches_creature(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    subject: &ObjectReference,
) -> bool {
    query.reference_object(source).is_some()
        && query.reference_object(subject).is_some()
        && super::turn_history::damaged_creature_this_turn(query, source, subject)
}
