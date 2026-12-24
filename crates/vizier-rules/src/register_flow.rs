//! Which registers an operation reads and defines.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use crate::{Operation, Register};

/// The registers that `operation` itself reads, without its nested blocks.
#[must_use]
pub fn reads(operation: &Operation) -> Vec<Register> {
    match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::Simultaneous { .. }
        | Operation::Return
        | Operation::Fail { .. } => Vec::new(),
        Operation::AsObjectSet { input, .. }
        | Operation::AsTarget { input, .. }
        | Operation::CheckedNegate { input, .. } => vec![*input],
        Operation::Query { inputs, .. }
        | Operation::Select { inputs, .. }
        | Operation::CountMoves { inputs, .. }
        | Operation::ProposeEvent { inputs, .. }
        | Operation::ProposeEventWithResult { inputs, .. }
        | Operation::ProposeZoneMoveThen { inputs, .. }
        | Operation::NativeCall { inputs, .. }
        | Operation::IntegerFunction { inputs, .. }
        | Operation::ApplyAction { inputs, .. }
        | Operation::EmitContribution { inputs, .. }
        | Operation::EmitSpellCostAdjustment { inputs, .. }
        | Operation::ChangeSpell { inputs, .. }
        | Operation::EmitGraveyardExile { inputs, .. }
        | Operation::EmitPlayPermission { inputs, .. }
        | Operation::EmitProtection { inputs, .. }
        | Operation::EmitProhibition { inputs, .. }
        | Operation::EmitRestriction { inputs, .. } => inputs.clone(),
        Operation::EmitDamageRule { rule } => rule.inputs().copied().collect(),
        Operation::SelectMatching {
            objects, inputs, ..
        }
        | Operation::SelectEntering {
            objects, inputs, ..
        } => std::iter::once(*objects)
            .chain(inputs.iter().copied())
            .collect(),
        Operation::ResolveRegion { owner, .. } => owner.iter().copied().collect(),
        Operation::AggregateObjects { objects, .. } => vec![*objects],
        Operation::ValidateTarget { target, .. } => vec![*target],
        Operation::CalculateCost { base, payer, .. } => vec![*base, *payer],
        Operation::PayCost { cost, payer, .. } => std::iter::once(*payer)
            .chain(cost.generic)
            .chain(cost.of)
            .collect(),
        Operation::Choose {
            player, options, ..
        } => vec![*player, *options],
        Operation::ChooseOutsideCard {
            player,
            inputs,
            also,
            ..
        } => std::iter::once(*player)
            .chain(inputs.iter().copied())
            .chain(*also)
            .collect(),
        Operation::Capture { value, .. } => vec![*value],
        Operation::CheckedSubtractFloorZero { left, right, .. }
        | Operation::CheckedAdd { left, right, .. }
        | Operation::CheckedSubtract { left, right, .. }
        | Operation::CompareInt { left, right, .. }
        | Operation::CheckedMultiply { left, right, .. } => vec![*left, *right],
        Operation::CheckedDivide {
            dividend, divisor, ..
        } => vec![*dividend, *divisor],
        Operation::ReplaceDamage {
            proposal,
            new_amount,
        } => vec![*proposal, *new_amount],
        Operation::If { condition, .. } => vec![*condition],
        Operation::ForEach { collection, .. } => vec![*collection],
    }
}

/// The register that `operation` itself defines. A loop also defines its item
/// inside its own block.
#[must_use]
pub const fn defines(operation: &Operation) -> Option<Register> {
    match operation {
        Operation::ConstInt { out, .. }
        | Operation::ConstBool { out, .. }
        | Operation::ConstDuration { out, .. }
        | Operation::ConstScheduleBoundary { out, .. }
        | Operation::ConstVoteDomain { out, .. }
        | Operation::ConstEntryValueDomain { out, .. }
        | Operation::ConstCapturedRule { out, .. }
        | Operation::ConstCombatMembership { out, .. }
        | Operation::ConstSubtype { out, .. }
        | Operation::AsObjectSet { out, .. }
        | Operation::LoadCapture { out, .. }
        | Operation::Query { out, .. }
        | Operation::ResolveRegion { out, .. }
        | Operation::Select { out, .. }
        | Operation::SelectMatching { out, .. }
        | Operation::SelectEntering { out, .. }
        | Operation::CountMoves { out, .. }
        | Operation::AggregateObjects { out, .. }
        | Operation::CalculateCost { out, .. }
        | Operation::PayCost { out, .. }
        | Operation::Choose { out, .. }
        | Operation::CheckedSubtractFloorZero { out, .. }
        | Operation::CheckedAdd { out, .. }
        | Operation::CheckedSubtract { out, .. }
        | Operation::CompareInt { out, .. }
        | Operation::CheckedDivide { out, .. }
        | Operation::CheckedNegate { out, .. }
        | Operation::CheckedMultiply { out, .. }
        | Operation::IntegerFunction { out, .. }
        | Operation::AsTarget { out, .. }
        | Operation::ProposeEventWithResult { out, .. } => Some(*out),
        Operation::NativeCall { output, .. } => *output,
        Operation::ValidateTarget { .. }
        | Operation::Capture { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::ApplyAction { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::If { .. }
        | Operation::ForEach { .. }
        | Operation::Simultaneous { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::Return
        | Operation::Fail { .. } => None,
    }
}

/// The nested blocks of `operation`, in order.
#[must_use]
pub fn blocks(operation: &Operation) -> Vec<&[Operation]> {
    match operation {
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => vec![then_operations, else_operations],
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => vec![operations],
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::ConstSubtype { .. }
        | Operation::AsObjectSet { .. }
        | Operation::LoadCapture { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::Choose { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::IntegerFunction { .. }
        | Operation::AsTarget { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::ApplyAction { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::Return
        | Operation::Fail { .. } => Vec::new(),
    }
}

/// The registers that `operations` read before they define them, by index.
/// A definition in a branch or a loop does not hold after that block.
#[must_use]
pub fn live_at_start(operations: &[Operation]) -> BTreeMap<u16, Register> {
    let mut live = BTreeMap::new();
    expose(operations, &BTreeSet::new(), &mut live);
    live
}

fn expose(operations: &[Operation], outer: &BTreeSet<u16>, live: &mut BTreeMap<u16, Register>) {
    let mut defined = outer.clone();
    for operation in operations {
        for register in reads(operation) {
            if !defined.contains(&register.index) {
                live.insert(register.index, register);
            }
        }
        for block in blocks(operation) {
            let mut inner = defined.clone();
            if let Operation::ForEach { item, .. } = operation {
                inner.insert(item.index);
            }
            expose(block, &inner, live);
        }
        if let Some(out) = defines(operation) {
            defined.insert(out.index);
        }
    }
}

/// How many times one run of `operations` can define the register, at any
/// depth. Only one arm of a condition runs, so two arms that define the same
/// register, as two copies of one branch do, define it once.
#[must_use]
pub fn definitions(operations: &[Operation], index: u16) -> usize {
    operations
        .iter()
        .map(|operation| {
            let inner = blocks(operation)
                .into_iter()
                .map(|block| definitions(block, index));
            usize::from(defines(operation).is_some_and(|out| out.index == index))
                + usize::from(
                    matches!(operation, Operation::ForEach { item, .. } if item.index == index),
                )
                + if matches!(operation, Operation::If { .. }) {
                    inner.max().unwrap_or(0)
                } else {
                    inner.sum()
                }
        })
        .sum()
}
