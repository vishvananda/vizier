//! "Flashback costs you pay cost {2} less": a static change of the cost of
//! each spell that is cast for the named keyword cost (rule 601.2f).

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    KeywordCast, NextSpell, Operation, Program, ProgramKind, SpellChange, SpellFrequency,
    StandingSpan, StandingSpells,
};

use super::prohibition::prohibited;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::vocabulary;

/// `None` is another rule, or a keyword cost that the engine does not mark.
pub(super) fn lower(players: &ir::PlayerSet, rule: &ir::PlayerRule) -> Option<Program> {
    let ir::PlayerRule::KeywordCost {
        keyword,
        cards: ir::ObjectFilter::Any,
        change,
        per: None,
        first_each_turn: false,
    } = rule
    else {
        return None;
    };
    let cast = if matches!(keyword, ir::CostedKeyword::Flashback) {
        KeywordCast::Flashback
    } else if matches!(keyword, ir::CostedKeyword::Dash) {
        KeywordCast::Dash
    } else if matches!(keyword, ir::CostedKeyword::Buyback) {
        KeywordCast::Buyback
    } else {
        return None;
    };
    let (amount, increase) = if let ir::KeywordCostChange::Reduce(amount) = change {
        (amount, false)
    } else if let ir::KeywordCostChange::Increase(amount) = change {
        (amount, true)
    } else {
        return None;
    };
    let amount = vocabulary::generic_mana_operand(amount)
        .or_else(|| reduction_symbol(amount))
        .filter(|amount| *amount > 0)?;
    let mut scope = Scope::default();
    scope.emitter.push(Operation::ChangeSpell {
        inputs: Vec::new(),
        next: Some(NextSpell {
            predicate: None,
            this_turn: false,
            standing: Some(StandingSpells {
                players: prohibited(players)?,
                frequency: SpellFrequency::Every,
                origin: None,
                span: StandingSpan::Static,
            }),
            origin: None,
        }),
        changes: vec![SpellChange::KeywordCost {
            cast,
            increase,
            amount,
        }],
    });
    Some(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// A "cost {2} less" that the tree states as a reduction symbol.
fn reduction_symbol(operand: &ir::Operand) -> Option<u32> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
    else {
        return None;
    };
    let [ir::Operand::Integer(amount)] = operands.as_slice() else {
        return None;
    };
    (family == "CostReductionSymbol" && form == "CostReduceGeneric")
        .then(|| u32::try_from(*amount).ok())
        .flatten()
}
