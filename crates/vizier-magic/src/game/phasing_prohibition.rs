//! "Can't phase in" and "can't phase out" (rule 101.2). A resolving effect
//! keeps the rule on fixed objects for its duration. A static ability states
//! "permanents can't phase in" as a rule of its source, because no selector
//! reads a permanent that is phased out.
//!
//! Work: one pass over the live effects for each permanent that would phase
//! out or in, and for each object that it is attached to.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::StaticRestriction;
use vizier_core::ObjectId;

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{MagicEventKind, RelationEndpoint, RelationKind};

/// Whether a rule keeps `object` from phasing out.
pub(super) fn cant_phase_out(query: RulesQuery<'_>, object: ObjectId) -> bool {
    super::unblockable::timed_object_rules(query, object).contains(&StaticRestriction::CantPhaseOut)
}

/// Whether a rule keeps `object` from phasing in. A permanent that phased out
/// indirectly returns only with what it is attached to (rule 702.26g).
fn cant_phase_in(query: RulesQuery<'_>, object: ObjectId) -> bool {
    let mut current = Some(object);
    // An attachment chain is finite and has no cycle (rule 303.4d).
    while let Some(object) = current {
        if super::unblockable::timed_object_rules(query, object)
            .contains(&StaticRestriction::CantPhaseIn)
        {
            return true;
        }
        current = query
            .magic_state()
            .relations()
            .iter()
            .find_map(|(_, relation)| {
                (relation.kind == RelationKind::Attachment
                    && relation.from == RelationEndpoint::Object(object))
                .then_some(relation.to)
            })
            .and_then(|host| {
                if let RelationEndpoint::Object(host) = host {
                    Some(host)
                } else {
                    None
                }
            });
    }
    false
}

/// Drops the changes that would phase in a permanent which a rule keeps out.
/// The changes of an object stay together, so none of them applies.
pub(super) fn withhold_phase_ins(
    query: RulesQuery<'_>,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if mutations.is_empty() {
        return Ok(());
    }
    let every = query
        .live_static_restrictions()?
        .iter()
        .any(|live| live.restriction == StaticRestriction::CantPhaseIn);
    mutations.retain(|mutation| {
        let object = if let MagicEventKind::PermanentChanged { object, .. }
        | MagicEventKind::ObjectDesignationsChanged { object, .. } = mutation
        {
            *object
        } else {
            return true;
        };
        !every && !cant_phase_in(query, object)
    });
    Ok(())
}
