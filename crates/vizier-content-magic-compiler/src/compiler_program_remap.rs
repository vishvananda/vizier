//! Relocate a composed typed program without changing its operation contracts.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_rules::{Operation, Register};

pub(super) fn operations(
    values: &mut [Operation],
    map: &impl Fn(Register) -> Register,
    slot_offset: u16,
) {
    for value in values {
        match value {
            Operation::ConstInt { out, .. }
            | Operation::ConstBool { out, .. }
            | Operation::ConstDuration { out, .. }
            | Operation::ConstScheduleBoundary { out, .. }
            | Operation::ConstEntryValueDomain { out, .. }
            | Operation::ConstVoteDomain { out, .. }
            | Operation::ConstCapturedRule { out, .. }
            | Operation::ConstCombatMembership { out, .. }
            | Operation::ConstSubtype { out, .. }
            | Operation::LoadCapture { out, .. } => *out = map(*out),
            Operation::AsObjectSet { out, input }
            | Operation::AsTarget { out, input }
            | Operation::CheckedNegate { out, input } => {
                *out = map(*out);
                *input = map(*input);
            }
            Operation::Query { out, inputs, .. }
            | Operation::Select { out, inputs, .. }
            | Operation::CountMoves { out, inputs, .. }
            | Operation::ProposeEventWithResult { out, inputs, .. }
            | Operation::IntegerFunction { out, inputs, .. } => {
                *out = map(*out);
                registers(inputs, map);
            }
            Operation::ResolveRegion { out, owner, .. } => {
                *out = map(*out);
                *owner = owner.map(map);
            }
            Operation::AggregateObjects { out, objects, .. } => {
                *out = map(*out);
                *objects = map(*objects);
            }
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
            } => {
                *out = map(*out);
                *objects = map(*objects);
                registers(inputs, map);
            }
            Operation::ValidateTarget { target, .. } => *target = map(*target),
            Operation::CalculateCost { out, base, payer } => {
                *out = map(*out);
                *base = map(*base);
                *payer = map(*payer);
            }
            Operation::PayCost { out, cost, payer } => {
                *out = map(*out);
                cost.generic = cost.generic.map(map);
                cost.of = cost.of.map(map);
                *payer = map(*payer);
            }
            Operation::ChooseOutsideCard {
                player,
                inputs,
                also,
                continuation_slot,
                ..
            } => {
                *continuation_slot += slot_offset;
                *player = map(*player);
                if let Some(also) = also {
                    *also = map(*also);
                }
                registers(inputs, map);
            }
            Operation::Choose {
                out,
                player,
                options,
                continuation_slot,
                ..
            } => {
                *continuation_slot += slot_offset;
                *out = map(*out);
                *player = map(*player);
                *options = map(*options);
            }
            Operation::Capture { value, .. } => *value = map(*value),
            Operation::CheckedSubtractFloorZero { out, left, right }
            | Operation::CheckedAdd { out, left, right }
            | Operation::CheckedSubtract { out, left, right }
            | Operation::CompareInt {
                out, left, right, ..
            }
            | Operation::CheckedMultiply { out, left, right } => {
                *out = map(*out);
                *left = map(*left);
                *right = map(*right);
            }
            Operation::CheckedDivide {
                out,
                dividend,
                divisor,
                ..
            } => {
                *out = map(*out);
                *dividend = map(*dividend);
                *divisor = map(*divisor);
            }
            Operation::ProposeEvent { inputs, .. }
            | Operation::EmitContribution { inputs, .. }
            | Operation::EmitSpellCostAdjustment { inputs, .. }
            | Operation::ChangeSpell { inputs, .. }
            | Operation::EmitGraveyardExile { inputs, .. }
            | Operation::EmitPlayPermission { inputs, .. }
            | Operation::EmitProtection { inputs, .. }
            | Operation::EmitProhibition { inputs, .. }
            | Operation::EmitRestriction { inputs, .. } => registers(inputs, map),
            Operation::EmitDamageRule { rule } => {
                for register in rule.inputs_mut() {
                    *register = map(*register);
                }
            }
            Operation::ApplyAction {
                inputs,
                continuation_slot,
                ..
            } => {
                registers(inputs, map);
                *continuation_slot = continuation_slot.map(|slot| slot + slot_offset);
            }
            Operation::ProposeZoneMoveThen {
                inputs,
                operations: nested,
            } => {
                registers(inputs, map);
                operations(nested, map, slot_offset);
            }
            Operation::ReplaceDamage {
                proposal,
                new_amount,
            } => {
                *proposal = map(*proposal);
                *new_amount = map(*new_amount);
            }
            Operation::NativeCall { inputs, output, .. } => {
                registers(inputs, map);
                *output = output.map(map);
            }
            Operation::If {
                condition,
                then_operations,
                else_operations,
            } => {
                *condition = map(*condition);
                operations(then_operations, map, slot_offset);
                operations(else_operations, map, slot_offset);
            }
            Operation::ForEach {
                collection,
                item,
                operations: nested,
                ..
            } => {
                *collection = map(*collection);
                *item = map(*item);
                operations(nested, map, slot_offset);
            }
            Operation::Simultaneous {
                operations: nested, ..
            } => operations(nested, map, slot_offset),
            Operation::Return | Operation::Fail { .. } => {}
        }
    }
}

fn registers(values: &mut [Register], map: &impl Fn(Register) -> Register) {
    for value in values {
        *value = map(*value);
    }
}
