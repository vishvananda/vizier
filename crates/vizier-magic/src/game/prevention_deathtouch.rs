//! A damage source's deathtouch is fixed on the proposed damage event.

use super::super::query::RulesQuery;
use crate::state::{DamageEvent, ObjectReference};

pub(super) fn mark(query: &RulesQuery<'_>, mut damage: DamageEvent) -> DamageEvent {
    let Some(keyword) = query
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Deathtouch")
    else {
        return damage;
    };
    for assignment in &mut damage.assignments {
        if assignment.deathtouch {
            continue;
        }
        assignment.deathtouch = match assignment.source {
            ObjectReference::Live(object) => query
                .current_characteristics(object)
                .is_ok_and(|characteristics| characteristics.keywords.contains(&keyword)),
            ObjectReference::LastKnown(last_known) => query
                .last_known(last_known)
                .is_some_and(|known| known.characteristics.keywords.contains(&keyword)),
        };
    }
    damage
}
