//! Targeted fixed-shield prevention clauses, with and without a rider that
//! turns the damage a shield prevented into counters at the next end step.

use crate::{PermanentType, TargetSpecPredicate};

/// A counter rider puts its counters on "that creature", so the shield it
/// rides on must target a creature.
pub(crate) fn counter_rider_target(predicate: &TargetSpecPredicate) -> bool {
    matches!(
        predicate,
        TargetSpecPredicate::PermanentTypes(types)
            if types.as_slice() == [PermanentType::Creature]
    )
}
