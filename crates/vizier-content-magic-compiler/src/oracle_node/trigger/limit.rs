//! Use limits of a triggered ability (rule 603.2h).

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::NodeTrigger;
use crate::{
    TriggerControllerScope, TriggerEventKind, TriggerObservationCondition, TriggerSubject,
};

/// An ability with a use limit (rule 603.2h) records each use on itself, and
/// the catalog keeps the limit for the events it observes: some uses each
/// turn, or one use for as long as its source is the same object.
pub(in crate::oracle_node) fn limit(
    lowering: &mut Lowering,
    limits: &ir::TriggerLimits,
    trigger: Option<&mut NodeTrigger>,
) -> Lowered<()> {
    let limit = match (limits.per_turn, limits.total) {
        (None, None) => return Ok(()),
        (Some(uses), None) if uses >= 1 => vizier_content_magic::TriggerUseLimit {
            uses,
            each_turn: true,
        },
        (None, Some(1)) => vizier_content_magic::TriggerUseLimit {
            uses: 1,
            each_turn: false,
        },
        (Some(_), None) | (_, Some(_)) => {
            return Err(lowering.refuse(
                "TriggerLimits",
                limits,
                NodeCapability::Engine("a use limit of this count and span"),
            ));
        }
    };
    let Some(trigger) = trigger else {
        return Ok(());
    };
    // One mark of an ability covers all of its events where one collector, or
    // the queue, admits each of them. An alternative is an ability of its own,
    // and the engine counts the alternatives of one line together.
    join_player_actions(trigger);
    if !std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .all(|spec| spec.event.shares_once_each_turn(&spec.additional_events))
    {
        return Err(lowering.refuse(
            "TriggerLimits",
            limits,
            NodeCapability::Engine("shared trigger limit"),
        ));
    }
    for spec in trigger.specs_mut() {
        // Untap observations use the catalog's dedicated per-grant tally.
        // Its admission contract is narrower than the general trait: the
        // event must be the source's own transition, with no condition to
        // combine with the limit.
        if spec.event == TriggerEventKind::BecomesUntapped
            && limit.uses == 1
            && limit.each_turn
            && spec.subject == TriggerSubject::Source
            && spec.controller_scope == TriggerControllerScope::SourceController
            && spec.observation_condition.is_none()
            && spec.intervening_condition.is_none()
        {
            spec.observation_condition = Some(TriggerObservationCondition::OnlyOnceEachTurn);
            continue;
        }
        if !spec.event.supports_once_each_turn() {
            return Err(lowering.refuse(
                "TriggerLimits",
                limits,
                NodeCapability::Engine("use limit on this event"),
            ));
        }
        // A departure observer spends the uses of one event together.
        if limit.uses > 1 && spec.from_zone == Some(crate::AbilityZone::Battlefield) {
            return Err(lowering.refuse(
                "TriggerLimits",
                limits,
                NodeCapability::Engine("several uses for a departure observer"),
            ));
        }
        let observation = spec.observation_condition.take().map(Box::new);
        spec.observation_condition = Some(if limit.uses == 1 && limit.each_turn {
            TriggerObservationCondition::OnceEachTurn(observation)
        } else {
            TriggerObservationCondition::UseLimit(limit, observation)
        });
    }
    Ok(())
}

/// Make one ability of alternatives that differ only in the player action.
fn join_player_actions(trigger: &mut NodeTrigger) {
    let action = |event| matches!(event, TriggerEventKind::PlayerAction(_));
    let shared = action(trigger.spec.event)
        && trigger.alternatives.iter().all(|other| {
            let mut same = other.clone();
            same.event = trigger.spec.event;
            action(other.event) && same == trigger.spec
        });
    if !shared {
        return;
    }
    for other in std::mem::take(&mut trigger.alternatives) {
        trigger.spec.additional_events.push(other.event);
    }
    trigger.spec.additional_events.sort();
    trigger.spec.additional_events.dedup();
}
