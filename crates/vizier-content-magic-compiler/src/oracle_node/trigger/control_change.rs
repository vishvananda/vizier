//! "Gains control of a permanent from another player" (rules 108.4 and 603.2).
//! The observer compares who controls a permanent before and after one event,
//! so a permanent that arrives or departs changes no controller here.

use oracle_ir_grammar::model::ir;

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::{NodeTrigger, TYPE, is_source, object_act, spec};
use crate::{AbilityZone, TriggerControllerScope, TriggerEventKind, TriggerSubject};

/// The scope of the trigger names the player who gains control. Each printed
/// form has one player of the other side: you lose what an opponent gains,
/// and another player loses what you gain.
pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    (from, to): (&ir::PlayerSet, &ir::PlayerSet),
    objects: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    use ir::PlayerRef::AbilityController as You;
    use ir::PlayerSet::{One, OpponentsOf, OthersThan};
    let mut changed = if lowering.battlefield_only()
        && matches!((from, to), (OthersThan(You), One(You)))
        && is_source(objects)
    {
        let mut changed = spec(TriggerEventKind::ControllerChanged, TriggerSubject::Source);
        changed.controller_scope = TriggerControllerScope::SourceController;
        changed
    } else if lowering.battlefield_only() && matches!((from, to), (One(You), OpponentsOf(You))) {
        let mut changed = spec(TriggerEventKind::ControllerChanged, TriggerSubject::Any);
        changed.controller_scope = TriggerControllerScope::OpponentOfSourceController;
        changed.object_filter = Some(lowering.field("objects", |lowering| {
            object_act::described(lowering, objects)
        })?);
        changed
    } else {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("former controller at the control observer"),
        ));
    };
    changed.from_zone = Some(AbilityZone::Battlefield);
    Ok(NodeTrigger::single(changed, true))
}
