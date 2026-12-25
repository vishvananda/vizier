//! "Can't transform" and "can't be turned face up" (rule 101.2): each place
//! that would make the change asks the rules of the permanent first.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::StaticRestriction;
use vizier_core::ObjectId;
use vizier_rules::{ObjectChange, ProhibitedAct};

use super::evaluator::{PredicateInput, predicate_holds};
use super::query::RulesQuery;
use crate::state::ObjectReference;

/// Whether a rule of `attachment` allows it to be attached to `host`
/// (rules 301.5 and 704.5n). Rules or predicates that cannot be read forbid
/// the attachment.
pub(super) fn can_attach_to(query: RulesQuery<'_>, attachment: ObjectId, host: ObjectId) -> bool {
    let Ok(rules) = query.attach_only_to_rules(attachment) else {
        return false;
    };
    if rules.is_empty() {
        return true;
    }
    let Ok(values) = query.current_characteristics_shared(attachment) else {
        return false;
    };
    rules.iter().all(|(predicate, words)| {
        let inputs = words
            .iter()
            .map(|word| PredicateInput::SubtypeName(word))
            .collect::<Vec<_>>();
        predicate_holds(
            &query,
            &ObjectReference::Live(host),
            predicate,
            &inputs,
            &values.text_substitutions,
        )
        .unwrap_or(false)
    })
}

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
