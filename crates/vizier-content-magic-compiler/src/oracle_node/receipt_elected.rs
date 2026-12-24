//! "When you do" after an instruction that leaves no receipt: the player can
//! always do it, or it acts on the cards that the player chose before. The
//! action of a "may" is a cost, which is paid also when an effect changes what
//! it does (rules 118.11, 118.12 and 603.12).
//!
//! Work: one note for each instruction.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, Register, ValueType};

use super::super::bindings::Scope;
use super::super::emit::Mark;
use super::{Performed, not_empty, public_zone};

/// The last operation of one instruction, and the set of chosen cards that it
/// acted on. No set is an action that is always done.
#[derive(Debug, Clone)]
pub(in crate::oracle_node) struct Elected {
    chosen: Option<Register>,
    made: Operation,
}

/// The test of an instruction that this note describes. `None` is every other
/// instruction.
#[expect(
    clippy::option_option,
    reason = "another instruction, one that is always done, or a chosen set"
)]
fn elected(scope: &Scope, operation: &ir::Operation) -> Option<Option<Register>> {
    let yourself = |players: &ir::PlayerSet| {
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    };
    // The set of an earlier choice. An empty one is a choice not made.
    let chosen = |objects: &ir::ObjectSet| {
        let ir::ObjectSet::Selected(choice) = objects else {
            return None;
        };
        let (set, _) = scope.selections.get(&choice.0)?;
        (set.value_type == ValueType::ObjectSet).then_some(Some(*set))
    };
    if let ir::Operation::Draw { players, amount } = operation {
        return (yourself(players) && matches!(amount, ir::Expr::Constant(1..))).then_some(None);
    }
    if let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients: ir::Recipients::Players(recipients),
        amount: ir::Expr::Constant(1..),
        additional,
        ..
    } = operation
    {
        return (yourself(recipients) && additional.is_empty()).then_some(None);
    }
    // A search is done also when it finds nothing (rule 701.23b).
    if let ir::Operation::Search { searcher, .. } = operation {
        return matches!(searcher, ir::PlayerRef::AbilityController).then_some(None);
    }
    // A move to a public zone reports its arrivals.
    if let ir::Operation::Move {
        objects,
        destination,
        ..
    } = operation
    {
        return public_zone(destination)
            .is_none()
            .then(|| chosen(objects))
            .flatten();
    }
    // A reveal of chosen cards is done when a card was chosen (rule 701.20a).
    if let ir::Operation::Reveal { objects } = operation {
        return chosen(objects);
    }
    if let ir::Operation::DiscardObjects { objects } = operation {
        return chosen(objects);
    }
    None
}

/// Note a lowered instruction. A note changes nothing.
pub(in crate::oracle_node) fn note(
    scope: &mut Scope,
    result: u32,
    operation: &ir::Operation,
    mark: Mark,
) {
    scope.elected.remove(&result);
    if result == u32::MAX {
        return;
    }
    let Some(chosen) = elected(scope, operation) else {
        return;
    };
    let made = scope
        .emitter
        .emitted_since(mark)
        .and_then(Iterator::last)
        .cloned();
    if let Some(made) = made {
        scope.elected.insert(result, Elected { chosen, made });
    }
}

/// The test of the noted instruction, in the block that made it.
pub(super) fn performed(scope: &mut Scope, result: u32) -> Option<Performed> {
    let Elected { chosen, made } = scope.elected.get(&result)?.clone();
    if !scope.emitter.current_block().contains(&made) {
        return None;
    }
    Some(match chosen {
        Some(set) => Performed::test(not_empty(scope, set)),
        None => Performed {
            happened: None,
            object: None,
        },
    })
}
