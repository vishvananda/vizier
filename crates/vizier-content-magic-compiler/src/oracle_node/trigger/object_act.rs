//! An act of one object on another: crew, saddle, enlist, attach and
//! unattach. The engine commits each act once with both objects, and one
//! observer tests the first against the subject of the trigger and the second
//! against [`TriggerObservationCondition::ActsOn`].

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::ObjectAct;

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{filter, targets};
use super::{NodeTrigger, TYPE, object_gap, other_object_event, source_event, spec};
use crate::{TargetSpecPredicate, TriggerEventKind, TriggerObservationCondition, TriggerSubject};

/// Lower an event of one object: an act of a permanent that the engine
/// commits, or an event of the source or of a described object.
pub(super) fn object_event(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    object_event: ir::ObjectEvent,
    objects: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    if object_event == ir::ObjectEvent::FinalChapterTriggers {
        if !lowering.battlefield_only() {
            return Err(lowering.refuse(
                TYPE,
                event,
                NodeCapability::Engine("chapter trigger observer outside the battlefield"),
            ));
        }
        let (subject, predicate) = if is_source(objects) {
            (TriggerSubject::Source, None)
        } else {
            let predicate = lowering.field("objects", |lowering| described(lowering, objects))?;
            (TriggerSubject::Any, Some(predicate))
        };
        let mut trigger = spec(TriggerEventKind::FinalChapterTriggered, subject);
        trigger.object_filter = predicate;
        Ok(NodeTrigger::single(trigger, true))
    } else if let Some(act) = single_act(object_event) {
        lower_single(lowering, event, (object_event, act), objects)
    } else if is_source(objects) {
        source_event(lowering, object_event)
    } else {
        other_object_event(lowering, object_event, objects)
    }
}

/// The act of one permanent that the engine commits for this event, if it
/// commits one.
fn single_act(event: ir::ObjectEvent) -> Option<ObjectAct> {
    match event {
        ir::ObjectEvent::Explores => Some(ObjectAct::Explores),
        ir::ObjectEvent::BecomesRenowned => Some(ObjectAct::BecomesRenowned),
        ir::ObjectEvent::Connives => Some(ObjectAct::Connives),
        ir::ObjectEvent::Fights => Some(ObjectAct::Fights),
        ir::ObjectEvent::Evolves => Some(ObjectAct::Evolves),
        ir::ObjectEvent::BecomesSaddled => Some(ObjectAct::BecomesSaddled),
        ir::ObjectEvent::Crewed => Some(ObjectAct::BecomesCrewed),
        ir::ObjectEvent::Trains => Some(ObjectAct::Trains),
        ir::ObjectEvent::EchoPaid => Some(ObjectAct::EchoPaid),
        ir::ObjectEvent::TappedForTeamwork => Some(ObjectAct::TappedForTeamwork),
        ir::ObjectEvent::LeavesBattlefield
        | ir::ObjectEvent::Attacks
        | ir::ObjectEvent::AttacksAlone
        | ir::ObjectEvent::Blocks
        | ir::ObjectEvent::BecomesBlocked
        | ir::ObjectEvent::AttacksAndIsNotBlocked
        | ir::ObjectEvent::BecomesTapped
        | ir::ObjectEvent::BecomesUntapped
        | ir::ObjectEvent::TurnsFaceUp
        | ir::ObjectEvent::Transforms
        | ir::ObjectEvent::BecomesMonstrous
        | ir::ObjectEvent::Mutates
        | ir::ObjectEvent::Specializes
        | ir::ObjectEvent::TappedForMana
        | ir::ObjectEvent::LeavesGraveyard
        | ir::ObjectEvent::LeavesWithoutDying
        | ir::ObjectEvent::PhasesIn
        | ir::ObjectEvent::PhasesOut
        | ir::ObjectEvent::Devoured
        | ir::ObjectEvent::Destroyed
        | ir::ObjectEvent::Sacrificed
        | ir::ObjectEvent::CumulativeUpkeepPaid
        | ir::ObjectEvent::FinalChapterResolves
        | ir::ObjectEvent::FinalChapterTriggers
        | ir::ObjectEvent::Countered
        | ir::ObjectEvent::Plotted => None,
    }
}

fn lower_single(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    (object_event, act): (ir::ObjectEvent, ObjectAct),
    objects: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    // The collector walks permanents only.
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine(object_gap::object_event_gap(object_event)),
        ));
    }
    let (subject, predicate) = if is_source(objects) {
        (TriggerSubject::Source, None)
    } else {
        let predicate = lowering.field("objects", |lowering| described(lowering, objects))?;
        (TriggerSubject::Any, Some(predicate))
    };
    let mut trigger = spec(TriggerEventKind::ObjectAct(act), subject);
    trigger.object_filter = predicate;
    Ok(NodeTrigger::single(trigger, true))
}

/// "Whenever a creature you control explores a land card": the act names what
/// the explorer revealed, a land card or a nonland card (rule 701.44a).
pub(super) fn explored_card(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    objects: &ir::ObjectFilter,
    cards: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    use ir::ObjectFilter as F;
    let land = |filter: &F| matches!(filter, F::CardType(CardType::Land));
    let act = if land(cards) {
        ObjectAct::ExploresLand
    } else if matches!(cards, F::Not(other) if land(other)) {
        ObjectAct::ExploresNonland
    } else {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("revealed card in the explore event"),
        ));
    };
    lower_single(lowering, event, (ir::ObjectEvent::Explores, act), objects)
}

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

pub(in crate::oracle_node) fn described(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
) -> Lowered<TargetSpecPredicate> {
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
