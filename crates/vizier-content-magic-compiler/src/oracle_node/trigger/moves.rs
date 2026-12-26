//! A zone change that is not an arrival on the battlefield or a death. A
//! permanent that leaves the battlefield is read as it last existed there
//! (rule 603.10a). A card that moves between other zones is read by what a
//! card has: it has no controller (rule 108.4).

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::ObjectPredicate;

use super::batch::{card_predicate, owner_of_graveyard, refused_members};
use super::subject::{SubjectView, lift_relations, zone_subject};
use super::{NodeTrigger, TYPE, spec};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::{
    AbilityZone, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, TriggerSubject, ZoneChangeReasonFilter,
};

/// The zone that a zone change event names, when the collector observes it.
pub(super) fn card_zone(zone: &ir::EventZone) -> Option<AbilityZone> {
    match zone {
        ir::EventZone::Graveyard => Some(AbilityZone::Graveyard),
        ir::EventZone::Hand => Some(AbilityZone::Hand),
        ir::EventZone::Library => Some(AbilityZone::Library),
        ir::EventZone::Exile => Some(AbilityZone::Exile),
        ir::EventZone::Battlefield
        | ir::EventZone::Stack
        | ir::EventZone::Command
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => None,
    }
}

/// Other objects move to a hand, a library, exile or a graveyard. A
/// permanent leaves the battlefield (rule 603.6c). Each other origin moves
/// cards.
pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    objects: &ir::ObjectFilter,
    from: Option<&ir::EventZone>,
    to: &ir::EventZone,
) -> Lowered<NodeTrigger> {
    if matches!(to, ir::EventZone::Battlefield) {
        return entry_from(lowering, event, objects, from);
    }
    // A card is put into the command zone from anywhere (rule 903.9).
    if matches!(to, ir::EventZone::Command) && from.is_none() {
        return cards(lowering, objects, None, AbilityZone::Command);
    }
    let Some(destination) = card_zone(to) else {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("a move between these zones at observation"),
        ));
    };
    match from {
        Some(ir::EventZone::Battlefield) => departure(lowering, objects, destination),
        // One card that leaves a graveyard looks back (rule 603.10a). Only
        // the group observer collects the sources of that look back.
        Some(ir::EventZone::Graveyard) => Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("look back for one card that leaves a graveyard"),
        )),
        None | Some(ir::EventZone::Hand | ir::EventZone::Library | ir::EventZone::Exile) => {
            cards(lowering, objects, from.and_then(card_zone), destination)
        }
        Some(
            ir::EventZone::Stack
            | ir::EventZone::Command
            | ir::EventZone::Ante
            | ir::EventZone::Outside
            | ir::EventZone::PlanarDeck,
        ) => Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("a move between these zones at observation"),
        )),
    }
}

/// "Enters from a graveyard": an entry that names the zone it came from. The
/// observer reads the permanent after it entered (rule 603.6d). A card that
/// was cast enters from the stack.
fn entry_from(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    objects: &ir::ObjectFilter,
    from: Option<&ir::EventZone>,
) -> Lowered<NodeTrigger> {
    let Some(
        origin @ (ir::EventZone::Graveyard
        | ir::EventZone::Hand
        | ir::EventZone::Library
        | ir::EventZone::Exile),
    ) = from
    else {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("a move between these zones at observation"),
        ));
    };
    let subject = lowering.field("objects", |lowering| {
        zone_subject(lowering, objects, SubjectView::Live)
    })?;
    let mut trigger = spec(
        TriggerEventKind::ZoneChange,
        if subject.includes_source {
            TriggerSubject::SourceOrMatching
        } else {
            TriggerSubject::Any
        },
    );
    trigger.from_zone = card_zone(origin);
    trigger.to_zone = Some(AbilityZone::Battlefield);
    trigger.object_filter = subject.predicate;
    trigger.controller_scope = subject.scope;
    trigger.exclude_source = subject.exclude_source;
    Ok(NodeTrigger::single(trigger, true))
}

/// A permanent leaves the battlefield for `to`. The collector tests the
/// filter on its last-known information.
fn departure(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    to: AbilityZone,
) -> Lowered<NodeTrigger> {
    let subject = lowering.field("objects", |lowering| {
        zone_subject(lowering, objects, SubjectView::Departure)
    })?;
    let mut trigger = spec(
        TriggerEventKind::ZoneChange,
        if subject.includes_source {
            TriggerSubject::SourceOrMatching
        } else {
            TriggerSubject::Any
        },
    );
    trigger.from_zone = Some(AbilityZone::Battlefield);
    trigger.to_zone = Some(to);
    trigger.object_filter = subject.predicate;
    trigger.controller_scope = subject.scope;
    trigger.exclude_source = subject.exclude_source;
    Ok(NodeTrigger::single(trigger, true))
}

/// "A card is put into a graveyard from anywhere other than the battlefield":
/// the card observer, which skips a card from the battlefield.
pub(super) fn from_elsewhere(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    let mut trigger = cards(lowering, objects, None, AbilityZone::Graveyard)?;
    trigger.spec.observation_condition = Some(TriggerObservationCondition::OriginNotBattlefield);
    Ok(trigger)
}

/// "Whenever a creature you control exploits a nontoken creature": the
/// creature that is sacrificed to any exploit ability of a permanent you
/// control, which you controlled too (rule 702.110).
pub(super) fn controlled_exploit(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    exploiters: &ir::ObjectFilter,
    others: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    let (mut scope, mut another) = (TriggerControllerScope::Any, false);
    let members = lift_relations(exploiters, &mut scope, &mut another);
    if scope != TriggerControllerScope::SourceController || another || !any_creature(&members) {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("exploit observer of this exploiting creature"),
        ));
    }
    let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
    trigger.from_zone = Some(AbilityZone::Battlefield);
    trigger.zone_change_reason = ZoneChangeReasonFilter::Sacrifice;
    trigger.observation_condition = Some(TriggerObservationCondition::Exploited);
    if !any_creature(others) {
        // The trigger tests the sacrificed creature as it last was.
        let subject = lowering.field("others", |lowering| {
            zone_subject(lowering, others, SubjectView::Departure)
        })?;
        trigger.object_filter = subject.predicate;
        trigger.exclude_source = subject.exclude_source;
    }
    trigger.controller_scope = TriggerControllerScope::SourceController;
    Ok(NodeTrigger::single(trigger, false))
}

/// Whether the filter says "a creature" and no more.
fn any_creature(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        return parts.iter().any(any_creature)
            && parts
                .iter()
                .all(|part| matches!(part, ir::ObjectFilter::Any) || any_creature(part));
    }
    matches!(filter, ir::ObjectFilter::CardType(CardType::Creature))
}

/// The members that are cards: a token is not a card (rule 111.6).
pub(super) fn only_cards(members: ir::ObjectFilter) -> ir::ObjectFilter {
    let nontoken = |term: &ir::ObjectFilter| matches!(term, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Token));
    let named = if let ir::ObjectFilter::AllOf(terms) = &members {
        terms.iter().any(nontoken)
    } else {
        nontoken(&members)
    };
    if named {
        members
    } else {
        ir::ObjectFilter::AllOf(vec![
            members,
            ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::Token)),
        ])
    }
}

/// Cards arrive in `to`, or leave a graveyard. A token is not a card
/// (rule 111.6). A card that can arrive face down or in a hidden zone
/// answers only its owner.
pub(super) fn cards(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    from: Option<AbilityZone>,
    to: AbilityZone,
) -> Lowered<NodeTrigger> {
    let mut scope = TriggerControllerScope::Any;
    let mut another = false;
    let mut members = lift_relations(objects, &mut scope, &mut another);
    // A card has no controller to test.
    if scope != TriggerControllerScope::Any {
        return Err(refused_members(lowering, objects));
    }
    if from == Some(AbilityZone::Graveyard) {
        let mut named = 0;
        members = owner_of_graveyard(&members, &mut named);
    }
    let members = only_cards(members);
    let Some(predicate) = card_predicate(lowering, "objects", &members)? else {
        return Err(refused_members(lowering, objects));
    };
    let public = from == Some(AbilityZone::Graveyard)
        || matches!(to, AbilityZone::Graveyard | AbilityZone::Command);
    let answered = matches!(
        &predicate,
        TargetSpecPredicate::ObjectMatching { predicate, .. } if public || owner_only(predicate)
    );
    if !answered {
        return Err(lowering.field("objects", |lowering| {
            lowering.refuse(
                "ObjectFilter",
                objects,
                NodeCapability::Engine(
                    "characteristics of a card that arrives hidden or face down",
                ),
            )
        }));
    }
    let mut change = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
    change.from_zone = from;
    change.to_zone = Some(to);
    change.object_filter = Some(predicate);
    change.exclude_source = another;
    Ok(NodeTrigger::single(change, true))
}

/// "Whenever a player mills a card" (rule 701.17). The observer reads the card
/// that the mill moved, whatever zone a replacement sent it to (701.17c). The
/// scope names the player who mills. `event` says whether a group of mills is
/// one occurrence for each player: "mills one or more cards".
pub(super) fn milled(
    lowering: &mut Lowering,
    event: ir::PlayerEvent,
    players: &ir::PlayerSet,
    objects: Option<&ir::ObjectFilter>,
) -> Lowered<NodeTrigger> {
    let scope = if matches!(players, ir::PlayerSet::All) {
        TriggerControllerScope::Any
    } else if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        TriggerControllerScope::SourceController
    } else if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        TriggerControllerScope::OpponentOfSourceController
    } else {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("these players at a mill observer"),
        ));
    };
    let mut change = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
    change.from_zone = Some(AbilityZone::Library);
    change.zone_change_reason = if event == ir::PlayerEvent::Mills {
        ZoneChangeReasonFilter::MillByEachPlayer
    } else {
        ZoneChangeReasonFilter::Mill
    };
    change.controller_scope = scope;
    if let Some(members) = objects {
        let Some(predicate) = card_predicate(lowering, "objects", members)? else {
            return Err(refused_members(lowering, members));
        };
        change.object_filter = Some(predicate);
    }
    Ok(NodeTrigger::single(change, true))
}

/// Whether the predicate reads only what a face-down card shows.
fn owner_only(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::OwnedBy(_)
            | ObjectPredicate::OwnedByOpponentOf(_)
            | ObjectPredicate::Token
    ) || matches!(
        predicate,
        ObjectPredicate::All(_) | ObjectPredicate::Any(_) | ObjectPredicate::Not(_)
    ) && predicate.children().iter().all(owner_only)
}
