//! Resolution payments of abilities that announce targets (rules 603.3d,
//! 608.2b, 608.2c and 118.12).

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, ValueType};

use super::super::{
    bindings::{Resolution, Scope},
    operation,
};

/// Emit the existing single-target action continuation. This consumes an
/// operation operand, leaving announcement and event validation to the frame.
pub(super) fn emit_effect(scope: &mut Scope, effect: &ir::Program) -> bool {
    if scope.resolution != Resolution::Triggered
        || !scope.bindings.single_permanent_target()
        || scope.optional_resolution
        || scope.object_choice.is_some()
        || scope.payment.is_some()
        || scope.controller_sacrifice.is_some()
    {
        return false;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::SetTapped {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }),
                    tapped: false,
                },
            ..
        },
    ] = effect.instructions.as_slice()
    else {
        return false;
    };
    let Some(target) = scope.bindings.target(slot.0, *index) else {
        return false;
    };
    if slot.0 != 0 || *index != 0 || target.register.value_type != ValueType::Target {
        return false;
    }
    let state = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: state,
        value: false,
    });
    operation::apply(
        scope,
        ActionKind::SetObjectTapped,
        vec![target.register, state],
        1,
    );
    true
}

/// Targets are announced before a resolution payment is offered, and the engine
/// keeps them on the stack ability (rules 603.3d and 608.2b). A payment whose
/// completion reads no choice in the place of a target can carry them.
pub(in crate::oracle_node) fn admits_targets(payment: &crate::ResolutionPaymentSpec) -> bool {
    use crate::ResolutionPaymentCostSpec as Cost;
    let cost = match &payment.cost {
        Cost::Fixed(cost) => !cost.symbols.is_empty(),
        Cost::FixedPlayerCounters { .. }
        | Cost::Life { .. }
        | Cost::MillCards { .. }
        | Cost::MoveSelectedPermanents { .. } => true,
        Cost::CostList { .. }
        | Cost::FixedReflexive { .. }
        | Cost::PlayerCounters { .. }
        | Cost::CollectEvidence { .. }
        | Cost::AnyAmount
        | Cost::AnyLife { .. }
        | Cost::DynamicGeneric(_)
        | Cost::SourceCounters { .. }
        | Cost::PerSelectedPermanent { .. }
        | Cost::MoveSelectedCards { .. }
        | Cost::PerSourceCounter { .. }
        | Cost::SourcePowerLife
        | Cost::PerSourceCounterLife { .. }
        | Cost::PerSourceCounterPlacement { .. }
        | Cost::PerSourceCounterAndLife { .. }
        | Cost::DiscardCards { .. }
        | Cost::AnteTopCardOfLibrary => false,
    };
    cost && payment.repetition == crate::ResolutionPaymentRepetition::Once
        && payment.preparation_effects.is_empty()
        && payment.alternate_effects.is_empty()
}

#[cfg(test)]
#[path = "payment_targets_tests.rs"]
mod tests;
