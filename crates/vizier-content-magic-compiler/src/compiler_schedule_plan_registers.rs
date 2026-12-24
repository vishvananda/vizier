//! Register bounds for nested scheduled programs.
use vizier_rules::{Operation, Program, Register};

pub(crate) fn maximum_register_index(program: &Program) -> u16 {
    program
        .parameters
        .iter()
        .map(|register| register.index)
        .chain(program.operations.iter().map(maximum_operation_register))
        .max()
        .unwrap_or(0)
}

fn maximum_operation_register(operation: &Operation) -> u16 {
    fn slice(registers: &[Register]) -> u16 {
        registers
            .iter()
            .map(|register| register.index)
            .max()
            .unwrap_or(0)
    }
    fn optional(register: Option<Register>) -> u16 {
        register.map_or(0, |register| register.index)
    }
    fn nested(operations: &[Operation]) -> u16 {
        operations
            .iter()
            .map(maximum_operation_register)
            .max()
            .unwrap_or(0)
    }

    match operation {
        Operation::ConstInt { out, .. }
        | Operation::ConstBool { out, .. }
        | Operation::ConstDuration { out, .. }
        | Operation::ConstScheduleBoundary { out, .. }
        | Operation::ConstEntryValueDomain { out, .. }
        | Operation::ConstVoteDomain { out, .. }
        | Operation::ConstCapturedRule { out, .. }
        | Operation::ConstCombatMembership { out, .. }
        | Operation::AsObjectSet { out, .. }
        | Operation::ConstSubtype { out, .. }
        | Operation::LoadCapture { out, .. }
        | Operation::ResolveRegion { out, .. }
        | Operation::CalculateCost { out, .. }
        | Operation::PayCost { out, .. }
        | Operation::CheckedSubtractFloorZero { out, .. }
        | Operation::CheckedAdd { out, .. }
        | Operation::CheckedSubtract { out, .. }
        | Operation::CompareInt { out, .. }
        | Operation::CheckedDivide { out, .. }
        | Operation::CheckedNegate { out, .. }
        | Operation::CheckedMultiply { out, .. }
        | Operation::AsTarget { out, .. }
        | Operation::ProposeEventWithResult { out, .. } => out.index,
        Operation::Query { out, inputs, .. }
        | Operation::Select { out, inputs, .. }
        | Operation::CountMoves { out, inputs, .. }
        | Operation::IntegerFunction { out, inputs, .. } => out.index.max(slice(inputs)),
        Operation::ChooseOutsideCard {
            player,
            inputs,
            also,
            ..
        } => player
            .index
            .max(slice(inputs))
            .max(also.map_or(0, |also| also.index)),
        Operation::AggregateObjects { out, objects, .. } => out.index.max(objects.index),
        Operation::SelectMatching {
            out,
            objects,
            inputs,
            ..
        }
        | Operation::SelectEntering {
            out,
            objects,
            inputs,
            ..
        } => out.index.max(objects.index).max(slice(inputs)),
        Operation::ValidateTarget { target, .. } | Operation::Capture { value: target, .. } => {
            target.index
        }
        Operation::Choose {
            out,
            player,
            options,
            ..
        } => out.index.max(player.index).max(options.index),
        Operation::ProposeEvent { inputs, .. }
        | Operation::EmitContribution { inputs, .. }
        | Operation::EmitSpellCostAdjustment { inputs, .. }
        | Operation::ChangeSpell { inputs, .. }
        | Operation::EmitGraveyardExile { inputs, .. }
        | Operation::EmitPlayPermission { inputs, .. }
        | Operation::EmitProtection { inputs, .. }
        | Operation::EmitProhibition { inputs, .. }
        | Operation::EmitRestriction { inputs, .. }
        | Operation::ApplyAction { inputs, .. } => slice(inputs),
        Operation::EmitDamageRule { rule } => rule
            .inputs()
            .map(|register| register.index)
            .max()
            .unwrap_or(0),
        Operation::ProposeZoneMoveThen { inputs, operations } => {
            slice(inputs).max(nested(operations))
        }
        Operation::ReplaceDamage {
            proposal,
            new_amount,
        } => proposal.index.max(new_amount.index),
        Operation::NativeCall { inputs, output, .. } => slice(inputs).max(optional(*output)),
        Operation::If {
            condition,
            then_operations,
            else_operations,
        } => condition
            .index
            .max(nested(then_operations))
            .max(nested(else_operations)),
        Operation::ForEach {
            collection,
            item,
            operations,
            ..
        } => collection.index.max(item.index).max(nested(operations)),
        Operation::Simultaneous { operations, .. } => nested(operations),
        Operation::Return | Operation::Fail { .. } => 0,
    }
}
