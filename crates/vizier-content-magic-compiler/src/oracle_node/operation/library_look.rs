//! Rules 701.22a and 701.25a: one player looks at the top cards, puts any
//! number on the bottom (scry) or into the graveyard (surveil) and the rest
//! on top in any order. Both wait for a player decision.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind,
    ValueType,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{movement, players, values};
use super::{apply, smaller_number};

/// Which look at the top of the library an action performs.
#[derive(Clone, Copy)]
pub(super) enum LibraryLook {
    Scry,
    Surveil,
}

pub(super) fn look_at_top(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
    look: LibraryLook,
) -> Lowered<()> {
    let player = lowering.field("players", |lowering| {
        players::lower_single_player(lowering, scope, players)
    })?;
    let printed = if let ir::Expr::Constant(count) = amount {
        let Some(count) = u16::try_from(*count)
            .ok()
            .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
        else {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("a look at more cards than the item bound"),
            ));
        };
        Some(count)
    } else {
        None
    };
    let library = movement::resolve_region(scope, RegionKind::Library, Some(player));
    let rest = match look {
        LibraryLook::Scry => library,
        LibraryLook::Surveil => {
            movement::resolve_region(scope, RegionKind::Graveyard, Some(player))
        }
    };
    let (count, bound) = if let Some(count) = printed {
        (scope.emitter.constant(i64::from(count)), count)
    } else {
        let number = lowering.field("amount", |lowering| {
            values::nonnegative(lowering, scope, amount)
        })?;
        let limit = scope.emitter.constant(i64::from(MAXIMUM_BOUNDED_ITEMS));
        (smaller_number(scope, limit, number), MAXIMUM_BOUNDED_ITEMS)
    };
    // Rule 701.22b: a look at zero cards does not happen.
    let looks = printed.is_none().then(|| {
        let zero = scope.emitter.constant(0);
        let looks = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out: looks,
            left: count,
            right: zero,
            comparison: IntegerComparison::GreaterThan,
        });
        scope.emitter.open_block();
        looks
    });
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    if matches!(look, LibraryLook::Surveil) {
        apply(
            scope,
            ActionKind::InspectLibraryTop,
            vec![player, player, count],
            bound,
        );
    }
    apply(
        scope,
        ActionKind::ReorderRegionTop,
        vec![player, library, count, rest],
        bound,
    );
    if let Some(condition) = looks {
        let then_operations = scope.emitter.close_block();
        scope.emitter.push(Operation::If {
            condition,
            then_operations,
            else_operations: Vec::new(),
        });
    }
    scope.keyword_actions.insert(match look {
        LibraryLook::Scry => "Scry",
        LibraryLook::Surveil => "Surveil",
    });
    Ok(())
}
