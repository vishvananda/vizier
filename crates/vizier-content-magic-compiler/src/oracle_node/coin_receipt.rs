//! Coin flips as receipts (rule 705). One engine action flips the coins and
//! captures the number of heads, or of flips won; a later condition or amount
//! reads that value, so a flip needs no special place among the instructions.
//! A player who wins or loses a flip calls it first (rule 705.2), by one
//! question for each coin. A series that ends at a lost flip asks before each
//! of its flips.
//!
//! Work: one draw for each coin, at most the item bound.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DIE_RESULT_CAPTURE, IntegerComparison,
    MAXIMUM_BOUNDED_ITEMS, Operation, Register, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};

/// The flips that later instructions can read, by result number.
#[derive(Debug, Default)]
pub(super) struct Receipts {
    flips: BTreeMap<u32, Flip>,
    latest: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
struct Flip {
    heads: Register,
    coins: Register,
    single: bool,
    called: bool,
}

/// Flip one coin.
pub(super) fn one(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    protocol: ir::CoinProtocol,
) -> Lowered<()> {
    let player = super::players::lower_player(lowering, scope, player)?;
    let coins = scope.emitter.constant(1);
    let calls = calls(scope, player, protocol, 1);
    flip(scope, (player, coins), calls, true);
    Ok(())
}

/// Flip several coins at once.
pub(super) fn several(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    count: &ir::Expr,
    protocol: ir::CoinProtocol,
) -> Lowered<()> {
    let player = super::players::lower_single_player(lowering, scope, players)?;
    let single = matches!(count, ir::Expr::Constant(1));
    if let ir::Expr::Constant(value) = count
        && !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(value)
    {
        return Err(lowering.refuse(
            "Expr",
            count,
            NodeCapability::Engine("no batch of this many coins"),
        ));
    }
    let fixed = if let ir::Expr::Constant(value) = count {
        u16::try_from(*value).ok()
    } else {
        None
    };
    if matches!(protocol, ir::CoinProtocol::Called) && fixed.is_none() {
        return Err(lowering.refuse(
            "Expr",
            count,
            NodeCapability::Engine("no call of a computed number of coins"),
        ));
    }
    let coins = super::values::lower_int(lowering, scope, count)?;
    let calls = calls(scope, player, protocol, fixed.unwrap_or(0));
    flip(scope, (player, coins), calls, single);
    Ok(())
}

/// "Flip a coin until you lose a flip" (rule 705). The player calls each
/// flip, and the capture is the number of flips won.
pub(super) fn until_loss(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
) -> Lowered<()> {
    let player = super::players::lower_single_player(lowering, scope, players)?;
    // The pause before a flip is found again from the program, so nothing
    // that changes the game can come before the series.
    if !scope.emitter.at_root()
        || !scope
            .emitter
            .current_block()
            .iter()
            .all(vizier_rules::choice_prefix::read_only)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no coin series after another instruction"),
        ));
    }
    super::operation::apply(
        scope,
        ActionKind::FlipUntilLoss,
        vec![player],
        MAXIMUM_BOUNDED_ITEMS,
    );
    let wins = captured(scope);
    // A series without a number is still the latest one.
    let Some(result) = scope.result else {
        return Ok(());
    };
    let lost = scope.emitter.constant(1);
    let coins = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedAdd {
        out: coins,
        left: wins,
        right: lost,
    });
    scope.coins.latest = Some(result);
    scope.coins.flips.insert(
        result,
        Flip {
            heads: wins,
            coins,
            single: false,
            called: true,
        },
    );
    Ok(())
}

/// Read the number of heads of the flips that were just applied. A later
/// random result replaces the capture, so the read is at once.
fn captured(scope: &mut Scope) -> Register {
    scope.emitter.capture(CaptureSpec {
        tag: DIE_RESULT_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    let heads = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::LoadCapture {
        out: heads,
        capture_tag: DIE_RESULT_CAPTURE,
    });
    heads
}

/// Ask the player for the call of each coin.
fn calls(
    scope: &mut Scope,
    player: Register,
    protocol: ir::CoinProtocol,
    count: u16,
) -> Option<Vec<Register>> {
    match protocol {
        ir::CoinProtocol::Called => Some(
            (0..count)
                .map(|_| super::flow::accepted_payment::ask(scope, player))
                .collect(),
        ),
        ir::CoinProtocol::Uncalled => None,
    }
}

/// A flip without a result has no later reader. It still happens, and its
/// winner is recorded (rule 705.2).
fn flip(
    scope: &mut Scope,
    (player, coins): (Register, Register),
    calls: Option<Vec<Register>>,
    single: bool,
) {
    let called = calls.is_some();
    let kind = if called {
        ActionKind::FlipCalledCoins
    } else {
        ActionKind::FlipCoins
    };
    let mut inputs = vec![player, coins];
    inputs.extend(calls.into_iter().flatten());
    super::operation::apply(scope, kind, inputs, MAXIMUM_BOUNDED_ITEMS);
    let heads = captured(scope);
    // A flip that no later text names by number has the largest number. A
    // later "for each flip you win" reads it as the latest flip.
    let Some(result) = scope.result else {
        return;
    };
    scope.coins.latest = Some(result);
    scope.coins.flips.insert(
        result,
        Flip {
            heads,
            coins,
            single,
            called,
        },
    );
}

/// Whether the outcome counts heads, and whether it is a result of a call.
const fn side(outcome: &ir::CoinOutcome) -> (bool, bool) {
    match outcome {
        ir::CoinOutcome::Won => (true, true),
        ir::CoinOutcome::Lost => (false, true),
        ir::CoinOutcome::Heads => (true, false),
        ir::CoinOutcome::Tails => (false, false),
    }
}

/// "If you win the flip" and "if it comes up heads".
pub(super) fn condition(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::CoinFlip { result, outcome } = condition else {
        return None;
    };
    let flip = *scope.coins.flips.get(&result.0)?;
    let (heads, called) = side(outcome);
    if called != flip.called || !flip.single {
        return Some(Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("no such outcome of this flip"),
        )));
    }
    let threshold = scope.emitter.constant(i64::from(heads));
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left: flip.heads,
        right: threshold,
        comparison: IntegerComparison::Equal,
    });
    Some(Ok(out))
}

/// "For each flip you win."
pub(super) fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    source: &ir::CoinCountSource,
    outcome: &ir::CoinOutcome,
) -> Lowered<Register> {
    let result = match source {
        ir::CoinCountSource::Receipt(id) => Some(id.0),
        ir::CoinCountSource::Latest => scope.coins.latest,
    };
    let Some(flip) = result.and_then(|id| scope.coins.flips.get(&id).copied()) else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("no flip receipt in this program"),
        ));
    };
    let (heads, called) = side(outcome);
    if called != flip.called {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("no such outcome of this flip"),
        ));
    }
    if heads {
        return Ok(flip.heads);
    }
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtract {
        out,
        left: flip.coins,
        right: flip.heads,
    });
    Ok(out)
}
