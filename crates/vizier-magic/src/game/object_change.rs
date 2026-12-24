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
    query
        .contributed_restrictions(object)
        .map_or(true, |restrictions| {
            restrictions.iter().any(|restriction| {
                matches!(
                    restriction,
                    StaticRestriction::Prohibition {
                        act: ProhibitedAct::Change(forbidden),
                        ..
                    } if *forbidden == change
                )
            })
        })
}
