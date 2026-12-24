//! An act of one object on another: crew, saddle, enlist, attach and
//! unattach. The engine commits each act once with both objects, and one
//! observer tests the first against the subject of the trigger and the second
//! against [`TriggerObservationCondition::ActsOn`].

use oracle_ir_grammar::model::ir;
use vizier_content_magic::ObjectAct;

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{filter, targets};
use super::{NodeTrigger, TYPE, object_gap, spec};
use crate::{TargetSpecPredicate, TriggerEventKind, TriggerObservationCondition, TriggerSubject};

/// The act that the engine commits for this relation, if it commits one.
pub(super) fn act(relation: ir::PairEvent) -> Option<ObjectAct> {
    match relation {
        ir::PairEvent::Crews => Some(ObjectAct::Crews),
        ir::PairEvent::Saddles => Some(ObjectAct::Saddles),
        ir::PairEvent::Enlists => Some(ObjectAct::Enlists),
        ir::PairEvent::BecomesAttachedTo => Some(ObjectAct::BecomesAttached),
        ir::PairEvent::BecomesUnattachedFrom => Some(ObjectAct::BecomesUnattached),
        ir::PairEvent::Blocks
        | ir::PairEvent::BecomesBlockedBy
        | ir::PairEvent::Exploits
        | ir::PairEvent::Mentors
        | ir::PairEvent::Stations
        | ir::PairEvent::ChampionedWith
        | ir::PairEvent::EntersAttachedTo
        | ir::PairEvent::TransformsInto => None,
    }
}

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    (relation, act): (ir::PairEvent, ObjectAct),
    objects: &ir::ObjectFilter,
    others: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    // The collector walks permanents only.
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine(object_gap::pair_event_gap(relation)),
        ));
    }
    let (subject, predicate) = if is_source(objects) {
        (TriggerSubject::Source, None)
    } else {
        let predicate = lowering.field("objects", |lowering| described(lowering, objects))?;
        (TriggerSubject::Any, Some(predicate))
    };
    let second = if matches!(others, ir::ObjectFilter::Any) {
        None
    } else if is_source(others) {
        Some(None)
    } else if act == ObjectAct::BecomesUnattached {
        // The second object can have left as the first one is unattached,
        // and no test reads what it last was.
        return Err(lowering.field("others", |lowering| {
            lowering.refuse(
                "ObjectFilter",
                others,
                NodeCapability::Engine("description of an object that was unattached from"),
            )
        }));
    } else {
        let predicate = lowering.field("others", |lowering| described(lowering, others))?;
        Some(Some(Box::new(predicate)))
    };
    let mut trigger = spec(TriggerEventKind::ObjectAct(act), subject);
    trigger.object_filter = predicate;
    trigger.observation_condition = second.map(TriggerObservationCondition::ActsOn);
    Ok(NodeTrigger::single(trigger, true))
}

fn is_source(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
}

fn described(lowering: &mut Lowering, objects: &ir::ObjectFilter) -> Lowered<TargetSpecPredicate> {
    let filter = filter::lower_reading(
        lowering,
        &mut Scope::default(),
        filter::Reads {
            source: true,
            ..filter::Reads::default()
        },
        objects,
    )?;
    targets::matching(vizier_content_magic::TargetObjectDomain::Permanent, filter)
        .map(|(_, predicate)| predicate)
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectFilter",
                objects,
                NodeCapability::Engine(
                    "trigger subscription that tests its subject with a predicate",
                ),
            )
        })
}
