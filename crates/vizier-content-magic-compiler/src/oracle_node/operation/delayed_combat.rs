use super::{ir, vocabulary};
pub(in crate::oracle_node) fn delayed_combat_fact(
    operation: &ir::Operation,
) -> Option<super::super::bindings::DelayedCombatFact> {
    if let ir::Operation::DealDamage {
        source: ir::ObjectRef::EventSubject,
        recipients:
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })),
        amount:
            ir::Expr::ObjectProperty {
                object: ir::ObjectRef::EventSubject,
                property: ir::Property::Power,
                information: ir::Information::CurrentOrLastKnown,
            },
        preventable: true,
        rider: None,
        additional,
    } = operation
        && additional.is_empty()
    {
        return Some(
            super::super::bindings::DelayedCombatFact::EventSubjectPowerDamage {
                slot: slot.0,
                index: *index,
            },
        );
    }
    if let ir::Operation::GainLife {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount:
            ir::Expr::ObjectProperty {
                object: ir::ObjectRef::Target { slot, index },
                property: ir::Property::Power,
                information: ir::Information::CurrentOrLastKnown,
            },
    } = operation
    {
        return Some(super::super::bindings::DelayedCombatFact::GainLifePower {
            slot: slot.0,
            index: *index,
        });
    }
    if let ir::Operation::PutCounters { placements } = operation
        && let [placement] = placements.as_slice()
        && placement.selection.is_none()
        && matches!(placement.amount, ir::Expr::Constant(1))
        && matches!(
            placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
    {
        return Some(super::super::bindings::DelayedCombatFact::SourceCounter(
            vocabulary::resolved_counter(&placement.kind)?,
        ));
    }
    super::super::continuous::delayed_combat_fact(operation)
}
