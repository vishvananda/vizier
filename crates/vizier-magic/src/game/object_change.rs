//! "Can't transform" and "can't be turned face up" (rule 101.2): each place
//! that would make the change asks the rules of the permanent first.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::StaticRestriction;
use vizier_core::ObjectId;
use vizier_rules::{ObjectChange, ProhibitedAct};

use super::query::RulesQuery;

/// Whether a rule of the permanent forbids the change. Rules that cannot be
/// read forbid it.
pub(super) fn prohibited(query: RulesQuery<'_>, object: ObjectId, change: ObjectChange) -> bool {
    stated(
        query,
        object,
        |act| matches!(act, ProhibitedAct::Change(forbidden) if *forbidden == change),
    )
}

/// Whether a rule of the permanent, of a static ability or of a resolved
/// effect, states an act that `found` accepts. Rules that cannot be read
/// forbid the change. It visits the rules of one object and the live effects
/// once.
pub(super) fn stated(
    query: RulesQuery<'_>,
    object: ObjectId,
    found: impl Fn(&ProhibitedAct) -> bool,
) -> bool {
    let found = |restriction: &StaticRestriction| matches!(restriction, StaticRestriction::Prohibition { act, .. } if found(act));
    query
        .contributed_restrictions(object)
        .map_or(true, |restrictions| {
            restrictions.iter().any(found)
                || super::unblockable::timed_object_rules(query, object)
                    .iter()
                    .any(found)
        })
}
