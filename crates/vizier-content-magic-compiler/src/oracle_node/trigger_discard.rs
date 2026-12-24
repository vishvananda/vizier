//! "Whenever PLAYERS discard CARDS" (rules 701.9 and 603.2c). A discard moves a
//! card out of a hand. The shared object predicate tests the card where it
//! arrives; a card in a hidden zone has no characteristics (rule 701.9c).
use super::{
    Lowered, Lowering, NodeCapability, NodeTrigger, TYPE, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter, batch, ir, scope_of, spec,
};
use crate::AbilityZone;

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    (players, cards): (&ir::PlayerSet, &ir::ObjectFilter),
    source_only: bool,
    kind: &ir::DiscardKind,
    grouping: &ir::DiscardGrouping,
) -> Lowered<NodeTrigger> {
    let by_opponent = match kind {
        ir::DiscardKind::Any => false,
        // "A spell or ability an opponent controls causes you to discard".
        ir::DiscardKind::CausedBy(ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
            ir::PlayerRef::AbilityController,
        ))) => true,
        ir::DiscardKind::CausedBy(_) => {
            return Err(lowering.refuse(
                TYPE,
                event,
                NodeCapability::Engine("this cause of a discard at its observer"),
            ));
        }
        ir::DiscardKind::Cycling => {
            return Err(lowering.refuse(
                TYPE,
                event,
                NodeCapability::Engine("test of the cycled card at the cycling observer"),
            ));
        }
    };
    let grouped = match grouping {
        ir::DiscardGrouping::Card => false,
        ir::DiscardGrouping::Player => true,
    };
    let this_card = matches!(cards, ir::ObjectFilter::SameObject(ir::ObjectRef::Source));
    if source_only || this_card {
        let cards = if this_card {
            &ir::ObjectFilter::Any
        } else {
            cards
        };
        let trigger = source(lowering, event, (players, cards), grouped)?;
        return Ok(caused(trigger, by_opponent));
    }
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(TYPE, event, NodeCapability::Engine("discard observer zone")));
    }
    let subject = if grouped {
        TriggerSubject::SimultaneousMatching
    } else {
        TriggerSubject::Any
    };
    let mut trigger = discard(subject);
    trigger.controller_scope = scope_of(players).ok_or_else(|| {
        lowering.field("players", |lowering| {
            lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Slot("discarding player"),
            )
        })
    })?;
    if !matches!(cards, ir::ObjectFilter::Any) {
        let Some(predicate) = batch::card_predicate(lowering, "cards", cards)? else {
            return Err(lowering.refuse(
                "ObjectFilter",
                cards,
                NodeCapability::Engine("discard observer that tests the card with this predicate"),
            ));
        };
        trigger.object_filter = Some(predicate);
    }
    let mut lowered = NodeTrigger::single(trigger, true);
    if grouped {
        // The body names no member of the event.
        lowered.captures = Some(Vec::new());
    }
    Ok(caused(lowered, by_opponent))
}

/// Keep only the discards that an opponent's spell or ability causes.
fn caused(mut trigger: NodeTrigger, by_opponent: bool) -> NodeTrigger {
    if by_opponent {
        trigger.spec.observation_condition =
            Some(crate::TriggerObservationCondition::CausedByOpponent);
    }
    trigger
}

/// "When you discard this card". The ability looks at the card that left the
/// hand, so it must function there.
fn source(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    (players, cards): (&ir::PlayerSet, &ir::ObjectFilter),
    grouped: bool,
) -> Lowered<NodeTrigger> {
    if grouped
        || !matches!(cards, ir::ObjectFilter::Any)
        || !matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        || !lowering
            .zones
            .as_ref()
            .is_some_and(|zones| zones.contains(&AbilityZone::Hand))
    {
        return Err(lowering.refuse(TYPE, event, NodeCapability::Slot("discarded source")));
    }
    let mut trigger = discard(TriggerSubject::Source);
    trigger.controller_scope = crate::TriggerControllerScope::SourceController;
    Ok(NodeTrigger::single(trigger, true))
}

fn discard(subject: TriggerSubject) -> crate::TriggerSpec {
    let mut trigger = spec(TriggerEventKind::ZoneChange, subject);
    trigger.from_zone = Some(AbilityZone::Hand);
    trigger.zone_change_reason = ZoneChangeReasonFilter::Discard;
    trigger
}
