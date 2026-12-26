//! "A spell or ability causes" an event (CR 603.2). The observer of the event
//! also reads the spell or ability that resolves as the event happens.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::context::{Lowered, Lowering, NodeCapability};
use super::trigger::NodeTrigger;
use crate::TriggerObservationCondition;

/// The event without its cause, and the cause, where an observer of the event
/// reads it. Every other caused event keeps its wrapper and its refusal.
///
/// A library is shuffled during a game only by a spell or ability (rule
/// 701.24), so "a spell or ability causes a player to shuffle" is each
/// shuffle. "Causes its controller to shuffle" stays refused: its observer
/// would compare the player with the controller of the cause.
pub(super) fn split(event: &ir::EventSpec) -> (&ir::EventSpec, Option<&ir::ObjectFilter>) {
    let ir::EventSpec::Caused {
        cause,
        event: inner,
    } = event
    else {
        return (event, None);
    };
    let read = matches!(
        inner.as_ref(),
        ir::EventSpec::ZoneChange { .. }
            | ir::EventSpec::Player {
                event: ir::PlayerEvent::GainsLife,
                objects: None,
                ..
            }
    );
    let every_shuffle = matches!(
        inner.as_ref(),
        ir::EventSpec::Player {
            event: ir::PlayerEvent::Shuffles,
            players: ir::PlayerSet::All,
            objects: None,
            ..
        }
    ) && matches!(cause, ir::ObjectFilter::Any);
    if read {
        (inner, Some(cause))
    } else if every_shuffle {
        (inner, None)
    } else {
        (event, None)
    }
}

/// Give the observer of `event` the cause that it has to read.
pub(super) fn attach(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    trigger: Option<&mut NodeTrigger>,
    cause: &ir::ObjectFilter,
) -> Lowered<()> {
    let Some(trigger) = trigger else {
        return Ok(());
    };
    let observed = if let ir::EventSpec::ZoneChange { .. } = event {
        opponents_cause(cause, trigger.spec.observation_condition.as_ref())
    } else {
        super::event_becomes_target::player_cause(lowering, cause)?
            .filter(|_| trigger.spec.observation_condition.is_none())
    };
    let Some(observed) = observed.filter(|_| trigger.alternatives.is_empty()) else {
        return Err(lowering.refuse(
            "ObjectFilter",
            cause,
            NodeCapability::Engine("this cause beside the observer of the event"),
        ));
    };
    trigger.spec.observation_condition = Some(observed);
    Ok(())
}

/// A move reads an opponent's spell or ability, alone or with a destination
/// of the observer's controller.
fn opponents_cause(
    cause: &ir::ObjectFilter,
    held: Option<&TriggerObservationCondition>,
) -> Option<TriggerObservationCondition> {
    if !matches!(
        cause,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
            ir::PlayerRef::AbilityController
        ))
    ) {
        return None;
    }
    match held {
        None => Some(TriggerObservationCondition::CausedByOpponent),
        Some(held) if *held == TriggerObservationCondition::ToSourceControllersZone => {
            Some(TriggerObservationCondition::CausedByOpponentToOwnZone)
        }
        Some(_) => None,
    }
}
