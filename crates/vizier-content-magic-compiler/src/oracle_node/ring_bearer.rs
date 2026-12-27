//! "Your Ring-bearer" as an operand. It is the creature that has the
//! designation while that player controls it (rules 701.54a and 701.54e),
//! so it is a set of at most one permanent. A player without a Ring-bearer
//! gives the empty set.
//!
//! Work: one selection visits each permanent once.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::Register;

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::objects;

/// The set that holds the Ring-bearer, if `object` names one.
pub(super) fn set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Option<Lowered<Register>> {
    let ir::ObjectRef::RingBearer(player) = object else {
        return None;
    };
    let bearers = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Players {
            players: ir::PlayerSet::One(player.clone()),
            zone: ir::EventZone::Battlefield,
        },
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::State(ir::ObjectState::RingBearer),
    };
    Some(objects::counted_set(lowering, scope, &bearers))
}
