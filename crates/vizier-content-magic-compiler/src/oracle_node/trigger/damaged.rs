//! "Whenever a creature with flying dealt damage by this creature this turn
//! dies": the observer of the damaged deaths, with further tests of the
//! creature as it last existed (rules 603.10a and 608.2h).

use crate::{AbilityZone, TriggerEventKind, TriggerSubject};
use oracle_ir_grammar::model::ir;

use super::{NodeTrigger, SubjectView, spec, zone_subject};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};

pub(super) fn narrowed(lowering: &mut Lowering, rest: &ir::ObjectFilter) -> Lowered<NodeTrigger> {
    let subject = lowering.field("objects", |lowering| {
        zone_subject(lowering, rest, SubjectView::Death)
    })?;
    // The observer has no test of the graveyard that the card goes to and
    // does not watch the source itself.
    if subject.to_controllers_graveyard || subject.includes_source {
        return Err(lowering.refuse(
            "ObjectFilter",
            rest,
            NodeCapability::Engine("damage record of a departed object"),
        ));
    }
    let mut trigger = spec(
        TriggerEventKind::ZoneChange,
        TriggerSubject::DamagedBySourceThisTurn,
    );
    trigger.from_zone = Some(AbilityZone::Battlefield);
    trigger.to_zone = Some(AbilityZone::Graveyard);
    trigger.object_filter = subject.predicate;
    trigger.controller_scope = subject.scope;
    trigger.exclude_source = subject.exclude_source;
    Ok(NodeTrigger::single(trigger, true))
}
