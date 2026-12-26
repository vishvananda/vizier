//! The objects that are present, which a rule or a target compares with.
//!
//! Work: one walk of the battlefield, or one look at each library, for each
//! test of an atom that asks. A game without such a card asks nothing.

use vizier_rules::{PresentSet, RegionKind};

use super::context::RulesQuery;
use crate::game::evaluator::RuntimeQueries;
use crate::state::ObjectReference;

pub(in crate::game) fn objects(
    query: &RulesQuery<'_>,
    set: PresentSet,
) -> Option<Vec<ObjectReference>> {
    match set {
        PresentSet::Battlefield => {
            let battlefield = query.region(RegionKind::Battlefield, None)?;
            Some(
                query
                    .rules_objects_in(battlefield)
                    .map(ObjectReference::Live)
                    .collect(),
            )
        }
        PresentSet::LibraryTops => {
            let mut tops = Vec::new();
            for player in query.players_in_turn_order() {
                let library = query.region(RegionKind::Library, Some(player))?;
                let top = query.objects_in(library).last().copied();
                tops.extend(top.map(ObjectReference::Live));
            }
            Some(tops)
        }
    }
}
