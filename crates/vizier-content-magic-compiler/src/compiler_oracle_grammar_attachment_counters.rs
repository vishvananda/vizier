//! Aura counters observed through upkeep, attachment taps and final removal.

use oracle_ir_grammar::model::ir;

use super::super::{
    Lowered, aura, counters, permanents, single_operation, unannounced, without_presentation,
};

pub(in crate::compiler::oracle_grammar) fn compound(
    ability: &ir::Ability,
    host: Option<aura::Host>,
) -> Option<Vec<Lowered>> {
    if !matches!(host, Some(aura::Host::Land)) {
        return None;
    }
    let ir::Ability::Triggered {
        event: ir::EventSpec::AnyOf(events),
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = without_presentation(ability)
    else {
        return None;
    };
    let [first, second] = events.as_slice() else {
        return None;
    };
    if !unannounced(announcement)
        || !((upkeep(first) && attached_tap(second)) || (attached_tap(first) && upkeep(second)))
    {
        return None;
    }
    let (counter, ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(1)))) =
        counters::remove_source(single_operation(body)?)?
    else {
        return None;
    };
    Some(
        crate::compiler_triggers::counter_events::upkeep_and_attached_tap(counters::source_change(
            counter, -1,
        )),
    )
}

fn upkeep(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        }
    )
}

fn attached_tap(event: &ir::EventSpec) -> bool {
    matches!(event, ir::EventSpec::Object {
        event: ir::ObjectEvent::BecomesTapped,
        objects: ir::ObjectFilter::SameObject(object),
    } if attachment(object))
}

fn attachment(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

pub(in crate::compiler::oracle_grammar::lowering) fn last_removed(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    use super::super::attached_effects::resolution_host;

    if !unannounced(announcement) || !matches!(host, Some(aura::Host::Land)) {
        return None;
    }
    let ir::EventSpec::Counters {
        change: ir::CounterChange::LastRemoved,
        kind: Some(kind),
        objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        by: None,
    } = event
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Destroy {
                    objects: ir::ObjectSet::One(destroyed),
                    regeneration: true,
                },
            ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    recipients:
                        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(
                            damaged,
                        ))),
                    amount: ir::Expr::Constant(amount),
                    preventable: true,
                    rider: None,
                    additional: additional_damage,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    if !resolution_host(destroyed) || !resolution_host(damaged) || *amount <= 0 {
        return None;
    }
    Some(
        crate::compiler_triggers::last_counter_removed::destroy_attached_and_damage(
            permanents::counter(kind)?,
            *amount,
        ),
    )
}
