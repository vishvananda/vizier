//! "Create a [described] token. When you do, ..." (rules 111.1 and 603.12a).
//! The ability triggers once for each such token that was created.
//!
//! A replacement effect can create more of them, other tokens beside them or
//! other tokens in their place (rule 614.1a). Only a token that fits the
//! description of the instruction is an event.
//!
//! Work: one filter of the created tokens and one visit for each that is left.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Register, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};

/// The types of the one token that `operation` creates for the controller. An
/// instruction that creates two of them is done once, whatever their number.
pub(super) fn description(operation: &ir::Operation) -> Option<Box<ir::ObjectFilter>> {
    let ir::Operation::CreateTokens {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        tokens,
        ..
    } = operation
    else {
        return None;
    };
    let [token] = tokens.as_slice() else {
        return None;
    };
    let ir::TokenRecipe::Defined(definition) = &token.recipe else {
        return None;
    };
    if !matches!(token.amount, ir::Expr::Constant(1)) || definition.card_types.is_empty() {
        return None;
    }
    let types = definition.card_types.iter().cloned();
    let subtypes = definition.subtypes.iter().cloned();
    Some(Box::new(ir::ObjectFilter::AllOf(
        types
            .map(ir::ObjectFilter::CardType)
            .chain(subtypes.map(ir::ObjectFilter::Subtype))
            .gather(),
    )))
}

/// The created tokens of the description, when `result` created one token and
/// this program can read its creation.
pub(super) fn described(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
) -> Option<Lowered<Register>> {
    let filter = scope.receipts.get(&result)?.token()?.clone();
    let created = super::tokens::created::known(scope, result)?;
    Some(
        super::filter::lower_filter(lowering, scope, &filter).and_then(|test| {
            super::objects::select_matching(lowering, scope, created, MAXIMUM_BOUNDED_ITEMS, test)
        }),
    )
}

/// Visit each of the `tokens` with the operations that `visit` emits.
pub(super) fn each(
    scope: &mut Scope,
    tokens: Register,
    visit: impl FnOnce(&mut Scope, Register) -> Lowered<()>,
) -> Lowered<()> {
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let visited = visit(scope, item);
    let operations = scope.emitter.close_block();
    visited?;
    scope.emitter.push(Operation::ForEach {
        collection: tokens,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Ok(())
}

#[cfg(test)]
#[path = "created_token_receipt_tests.rs"]
mod tests;
