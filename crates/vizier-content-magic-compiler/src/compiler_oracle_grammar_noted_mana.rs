//! Note the actual activation payment and spend a charge to restore its mana type.

use oracle_ir_grammar::model::ir;

use super::{Lowered, activation, counters, single_operation, unannounced};
use crate::CounterKind;

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, ObjectRef::Source, ObjectSet, Operation, PlayerRef, PlayerSet};
    if !unannounced(announcement) {
        return None;
    }
    if let [
        Effect { operation, .. },
        Effect {
            operation: Operation::Note(ir::NoteKind::ManaSpent { amount: false }),
            ..
        },
    ] = body.instructions.as_slice()
    {
        let (ObjectSet::One(Source), CounterKind::Charge, 1) = counters::placement(operation)?
        else {
            return None;
        };
        let activation = activation::fixed_activation(cost, limits)?;
        if activation.source_counter_cost.is_none()
            && !activation.source_disposition.leaves_battlefield()
        {
            return crate::compiler_mana::note_paid_mana_kind(activation);
        }
        return None;
    }
    let Operation::AddMana {
        players: PlayerSet::One(PlayerRef::AbilityController),
        mana: ir::ManaProduction::LastNoted { amount: false },
        restriction: None,
    } = single_operation(body)?
    else {
        return None;
    };
    let activation = activation::fixed_activation(cost, limits)?;
    (activation.taps_source
        && activation
            .mana_cost
            .as_ref()
            .is_none_or(|cost| cost.symbols.is_empty())
        && matches!(
            activation.source_counter_cost,
            Some(crate::SourceCounterCostSpec {
                counter: CounterKind::Charge,
                count: 1,
            })
        ))
    .then(|| crate::compiler_mana::add_noted_mana_kind(activation))
}
