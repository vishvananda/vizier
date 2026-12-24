//! Impending (CR 702.176a): a permanent spell cast for its impending cost
//! enters with the printed number of time counters. The election is the one
//! of `surge`; the layer rule is in `state`.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;
use vizier_rules::Operation;

use super::MagicEngine;
pub(super) use crate::state::IMPENDING_CAST;
use crate::state::{CastMethod, ObjectRole};

/// The time counters that the spell's permanent enters with. `None` is a
/// spell that was not cast for an impending cost. A copy of such a spell was
/// not cast, but it keeps the paid costs of the original (CR 707.10), and its
/// token is cast from no cost, so it keeps none here.
pub(super) fn entry_counters(engine: &MagicEngine, object: ObjectId) -> Option<i64> {
    let state = engine.state.objects().get(object)?;
    let ObjectRole::Spell(spell) = &state.role else {
        return None;
    };
    if spell.cast_via != CastMethod::Alternative(IMPENDING_CAST) {
        return None;
    }
    // The elected ability states the number as its only constant.
    let program = super::surge::ability(engine, object)?.programs.resolution?;
    match engine
        .pack
        .catalog()
        .program(program)?
        .operations
        .as_slice()
    {
        [Operation::ConstInt { value, .. }, Operation::Return] => Some(*value),
        _ => None,
    }
}
