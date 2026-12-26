//! "Whenever you cast or copy a spell" and "whenever you copy a spell".
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::{NodeTrigger, TYPE, cast};
use crate::{TriggerEventKind, TriggerSubject};

/// Cast and copy are distinct events with the same controller and spell
/// predicate. The catalog shares their subscription and fires once per event.
pub(super) fn cast_or_copy(
    lowering: &mut Lowering,
    events: &[ir::EventSpec],
) -> Lowered<Option<NodeTrigger>> {
    let [first, second] = events else {
        return Ok(None);
    };
    let (cast_event, copy_event) = if matches!(
        first,
        ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            ..
        }
    ) {
        (first, second)
    } else {
        (second, first)
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells,
    } = cast_event
    else {
        return Ok(None);
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Copy,
        players: copy_players,
        spells: copy_spells,
    } = copy_event
    else {
        return Ok(None);
    };
    let matches_event = |who: &ir::PlayerSet, filter: &ir::ObjectFilter| {
        use ir::ObjectFilter::CardType as Type;
        (super::super::players::is_controller(who) || opponents(who))
            && matches!(filter,ir::ObjectFilter::AnyOf(types) if matches!(types.as_slice(),
                [Type(CardType::Instant),Type(CardType::Sorcery)]|[Type(CardType::Sorcery),Type(CardType::Instant)]))
    };
    if !lowering.battlefield_only()
        || !matches_event(players, spells)
        || !matches_event(copy_players, copy_spells)
        || !super::super::players::same_set(players, copy_players)
    {
        return Ok(None);
    }
    let mut trigger = cast(lowering, cast_event, &ir::SpellEvent::Cast, players, spells)?;
    trigger
        .spec
        .additional_events
        .push(TriggerEventKind::SpellCopied);
    Ok(Some(trigger))
}

fn opponents(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    )
}

/// "Whenever you copy a spell": the observer of casts, moved to the copy
/// event. A restriction that only a cast can answer stays refused.
pub(super) fn copy_alone(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    let mut trigger = cast(lowering, event, &ir::SpellEvent::Cast, players, spells)?;
    if !lowering.battlefield_only()
        || trigger.spec.event != TriggerEventKind::SpellCast
        || trigger.spec.subject != TriggerSubject::Any
        || !trigger.spec.additional_events.is_empty()
        || trigger.spec.observation_condition.is_some()
        || trigger.spec.intervening_condition.is_some()
        || trigger.captures.is_some()
        || !trigger.alternatives.is_empty()
    {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("observer of a copied spell alone"),
        ));
    }
    trigger.spec.event = TriggerEventKind::SpellCopied;
    Ok(trigger)
}
