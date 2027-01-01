//! Deterministic semantic work prices shared by verification and execution.

use crate::{
    NativeRegistryIr, NativeSignatureIr, OperationIr as Operation, ProgramAction, ProgramQuery,
    ProposalKind, SelectorKind,
};

pub const CONSTANT: u64 = 1;
pub const QUERY: u64 = 2;
pub const SELECTION_BASE: u64 = 2;
pub const TARGET_VALIDATION: u64 = 3;
pub const COST: u64 = 3;
pub const CHOICE_BASE: u64 = 3;
pub const CAPTURE: u64 = 1;
pub const INTEGER: u64 = 1;
/// A primality test makes up to a thousand trial divisions.
pub const PRIME_TEST: u64 = 8;
pub const TARGET_ADDRESS: u64 = 1;
pub const PROPOSAL: u64 = 2;
pub const PROPOSAL_WITH_RESULT: u64 = 3;
pub const REPLACEMENT: u64 = 2;
pub const EMISSION: u64 = 1;
pub const BRANCH: u64 = 1;
pub const ITERATION: u64 = 1;
pub const SIMULTANEOUS_BASE: u64 = 1;
pub const TERMINATOR: u64 = 1;

pub(crate) const fn proposal_with_result(kind: ProposalKind) -> u64 {
    match kind {
        ProposalKind::ZoneMove | ProposalKind::DestroyObjects => {
            PROPOSAL_WITH_RESULT + 2 * crate::MAXIMUM_BOUNDED_ITEMS as u64
        }
        ProposalKind::CreateToken | ProposalKind::CreateTokenCopy => {
            PROPOSAL_WITH_RESULT + crate::MAXIMUM_BOUNDED_ITEMS as u64
        }
        _ => PROPOSAL_WITH_RESULT,
    }
}

#[must_use]
pub fn bounded(base: u64, per_item: u64, maximum: u16) -> Option<u64> {
    per_item
        .checked_mul(u64::from(maximum))
        .and_then(|items| base.checked_add(items))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Overflow,
    UnknownNative(u32),
}

/// Price one query including its game-declared bounded traversal.
#[must_use]
pub fn query<Q: ProgramQuery<A>, A>(kind: Q) -> Option<u64> {
    QUERY.checked_add(kind.contract().maximum_additional_work)
}

/// Price a bounded selection, charging every alternative comparison.
#[must_use]
pub fn selection(kind: SelectorKind, input_count: usize, maximum: u16) -> Option<u64> {
    let per_item = match kind {
        SelectorKind::ObjectsInSetWithAnySubtype => {
            u64::try_from(input_count.checked_sub(1)?).ok()?
        }
        SelectorKind::ObjectsInSetByCardNames => {
            let names =
                u64::try_from(input_count.checked_sub(2)? / crate::CARD_NAME_HASH_WORDS).ok()?;
            return bounded(SELECTION_BASE.checked_add(names)?, names, maximum);
        }
        SelectorKind::ObjectsInSetByManaValue => {
            let tests = u64::try_from(input_count.checked_sub(2)? / 2).ok()?;
            return bounded(SELECTION_BASE.checked_add(tests)?, 1 + tests, maximum);
        }
        SelectorKind::ObjectsWithOwnersChosenType
        | SelectorKind::ObjectsWithControllersChosenColor => {
            let visits = QUERY * u64::from(crate::MAXIMUM_BOUNDED_ITEMS);
            return bounded(SELECTION_BASE + visits, 2 * QUERY, maximum);
        }
        SelectorKind::ObjectsInSetByPower => QUERY + INTEGER,
        SelectorKind::ObjectsInGraveyardsOfPlayers | SelectorKind::ObjectsInHandsOfPlayers => {
            let owner_work = QUERY * u64::from(crate::MAXIMUM_BOUNDED_ITEMS);
            return bounded(SELECTION_BASE + owner_work, 1, maximum);
        }
        // Card-zone type queries can inspect both halves of a split card.
        SelectorKind::ObjectsInSetByRegionCardType => 2 * QUERY,
        SelectorKind::PossibleBranchOptions => {
            let tests = u64::try_from(input_count).ok()?;
            return bounded(SELECTION_BASE.checked_add(tests)?, 1, maximum);
        }
        // Each input can hold the bound.
        SelectorKind::ObjectSetUnion => 2,
        // A split card can read two costs and a meld card can check three components.
        SelectorKind::ObjectsInSetWithCardProperty => 3 * QUERY,
        SelectorKind::UnionOfOrderedObjectSubsets => {
            let subsets = u64::try_from(input_count.checked_sub(1)?).ok()?;
            return bounded(SELECTION_BASE.checked_add(subsets)?, 1 + subsets, maximum);
        }
        // Magic has five basic land types. The selector tests the rule category.
        SelectorKind::ObjectsInSetWithBasicLandType => 5,
        _ => 1,
    };
    bounded(SELECTION_BASE, per_item, maximum)
}

/// Price a predicate selection: each member answers at most one query per
/// atom.
#[must_use]
pub fn matching(predicate: &crate::ObjectPredicate, maximum: u16) -> Option<u64> {
    let atoms = u64::try_from(predicate.nodes()).ok()?;
    bounded(SELECTION_BASE, QUERY.checked_mul(atoms)?, maximum)
}

/// One pass over the facts of the turn: each fact answers at most one query per
/// atom.
#[must_use]
pub fn count_moves(predicate: Option<&crate::ObjectPredicate>) -> Option<u64> {
    let atoms = u64::try_from(predicate.map_or(0, crate::ObjectPredicate::nodes)).ok()?;
    QUERY.checked_mul(atoms.checked_add(1)?)
}

/// One characteristic read and one integer reduction per object.
#[must_use]
pub fn aggregate(maximum: u16) -> u64 {
    QUERY + (QUERY + INTEGER) * u64::from(maximum)
}

/// Price one action at its admitted item bound.
#[must_use]
pub fn action<A: ProgramAction>(kind: A, item_bound: u16) -> Option<u64> {
    let contract = kind.contract();
    bounded(contract.base_work, contract.per_item_work, item_bound)
}

/// Price one registered native call at its admitted item bound.
#[must_use]
pub fn native<A>(signature: &NativeSignatureIr<A>, item_bound: u16) -> Option<u64> {
    bounded(signature.base_work, signature.per_item_work, item_bound)
}

/// Price the current instruction, excluding nested instruction bodies. The
/// interpreter charges those bodies as it visits them; the verifier combines
/// their worst-case work according to branch, iteration and batch semantics.
///
/// This is not instruction admission: operand types, bounds, capabilities and
/// scopes must already have been verified before execution.
/// # Errors
/// Refuses unknown native operations or arithmetic overflow in declared prices.
pub fn operation<Q: ProgramQuery<A>, A: ProgramAction, C>(
    registry: &NativeRegistryIr<A>,
    operation: &Operation<Q, A, C>,
) -> Result<u64, Error> {
    let work = match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. } => CONSTANT,
        Operation::Query { kind, .. } => query(*kind).ok_or(Error::Overflow)?,
        Operation::ResolveRegion { .. } => QUERY,
        Operation::Select {
            selector,
            inputs,
            maximum,
            ..
        } => selection(*selector, inputs.len(), *maximum).ok_or(Error::Overflow)?,
        Operation::SelectMatching {
            predicate, maximum, ..
        }
        | Operation::SelectEntering {
            predicate, maximum, ..
        } => matching(predicate, *maximum).ok_or(Error::Overflow)?,
        Operation::CountMoves { predicate, .. } => {
            count_moves(predicate.as_ref()).ok_or(Error::Overflow)?
        }
        Operation::AggregateObjects { maximum, .. } => aggregate(*maximum),
        Operation::ValidateTarget { .. } => TARGET_VALIDATION,
        Operation::CalculateCost { .. } | Operation::PayCost { .. } => COST,
        Operation::Choose { maximum, .. } => {
            bounded(CHOICE_BASE, 1, *maximum).ok_or(Error::Overflow)?
        }
        Operation::Capture { .. } => CAPTURE,
        Operation::ChooseOutsideCard { predicate, .. } => {
            matching(predicate, crate::MAXIMUM_BOUNDED_ITEMS).ok_or(Error::Overflow)?
        }
        Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::IntegerFunction {
            function: crate::IntegerFunction::Power | crate::IntegerFunction::Choose,
            ..
        } => INTEGER,
        Operation::IntegerFunction {
            function: crate::IntegerFunction::IsPrime,
            ..
        } => PRIME_TEST,
        Operation::AsTarget { .. } => TARGET_ADDRESS,
        Operation::ProposeEvent { .. } => PROPOSAL,
        Operation::ProposeEventWithResult { kind, .. } => proposal_with_result(*kind),
        Operation::ProposeZoneMoveThen { .. } => {
            PROPOSAL.checked_add(BRANCH).ok_or(Error::Overflow)?
        }
        Operation::ReplaceDamage { .. } => REPLACEMENT,
        Operation::NativeCall {
            operation_id,
            item_bound,
            ..
        } => {
            let signature = registry
                .get(*operation_id)
                .ok_or(Error::UnknownNative(*operation_id))?;
            native(signature, *item_bound).ok_or(Error::Overflow)?
        }
        Operation::ApplyAction {
            kind, item_bound, ..
        } => action(*kind, *item_bound).ok_or(Error::Overflow)?,
        Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. } => EMISSION,
        Operation::If { .. } => BRANCH,
        Operation::ForEach { .. } => ITERATION,
        Operation::Simultaneous { maximum, .. } => {
            bounded(SIMULTANEOUS_BASE, 1, *maximum).ok_or(Error::Overflow)?
        }
        Operation::Return | Operation::Fail { .. } => TERMINATOR,
    };
    Ok(work)
}

#[cfg(test)]
#[path = "work_price_tests.rs"]
mod tests;
