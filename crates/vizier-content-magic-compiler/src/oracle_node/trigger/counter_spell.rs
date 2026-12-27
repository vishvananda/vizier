//! The trigger of a spell that a spell or an ability counters.

use oracle_ir_grammar::model::ir;

use super::{NodeTrigger, spec};
use crate::{TriggerControllerScope, TriggerEventKind, TriggerSubject};

/// Whether the filter describes spells together with abilities.
fn is_spell_or_ability(filter: &ir::ObjectFilter) -> bool {
    fn collect(filter: &ir::ObjectFilter, seen: &mut (bool, bool, bool)) -> bool {
        if let ir::ObjectFilter::AnyOf(parts) = filter {
            return !parts.is_empty() && parts.iter().all(|part| collect(part, seen));
        }
        if matches!(filter, ir::ObjectFilter::OnStack(ir::StackTrait::Spell)) {
            seen.0 = true;
            return true;
        }
        if matches!(filter, ir::ObjectFilter::OnStack(ir::StackTrait::Activated)) {
            seen.1 = true;
            return true;
        }
        if matches!(filter, ir::ObjectFilter::OnStack(ir::StackTrait::Triggered)) {
            seen.2 = true;
            return true;
        }
        false
    }
    let mut seen = (false, false, false);
    collect(filter, &mut seen) && seen.0 && (seen.1 || seen.2)
}

/// "Whenever a spell or ability counters a spell": the trigger of the event
/// `inner` that `cause` brings about, if the engine observes it.
pub(super) fn caused_counter_spell(
    cause: &ir::ObjectFilter,
    inner: &ir::EventSpec,
) -> Option<NodeTrigger> {
    let ir::EventSpec::Object {
        event: ir::ObjectEvent::Countered,
        objects,
    } = inner
    else {
        return None;
    };
    if !matches!(
        objects,
        ir::ObjectFilter::Any | ir::ObjectFilter::OnStack(ir::StackTrait::Spell)
    ) {
        return None;
    }
    let scope = if matches!(
        cause,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    ) {
        TriggerControllerScope::SourceController
    } else if matches!(
        cause,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
            ir::PlayerRef::AbilityController
        ))
    ) {
        TriggerControllerScope::OpponentOfSourceController
    } else if matches!(cause, ir::ObjectFilter::Any) || is_spell_or_ability(cause) {
        TriggerControllerScope::Any
    } else if let ir::ObjectFilter::AllOf(parts) = cause {
        match parts.as_slice() {
            [kind, controller] | [controller, kind] if is_spell_or_ability(kind) => {
                if matches!(
                    controller,
                    ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                        ir::PlayerRef::AbilityController
                    ))
                ) {
                    TriggerControllerScope::SourceController
                } else if matches!(
                    controller,
                    ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
                        ir::PlayerRef::AbilityController
                    ))
                ) {
                    TriggerControllerScope::OpponentOfSourceController
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    } else if is_spell_or_ability(cause) {
        TriggerControllerScope::Any
    } else {
        return None;
    };
    let mut trigger = spec(
        TriggerEventKind::PlayerAction(crate::PlayerAction::CounterSpell),
        TriggerSubject::Any,
    );
    trigger.controller_scope = scope;
    Some(NodeTrigger::single(trigger, true))
}
