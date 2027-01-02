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
    MAXIMUM_BOUNDED_ITEMS, Operation, QueryKind, Register, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};

/// The flips that later instructions can read, by result number.
#[derive(Debug, Default)]
pub(super) struct Receipts {
    flips: BTreeMap<u32, Flip>,
    latest: Option<u32>,
    /// The players of the last loop of flips, by the side of their coin.
    players: Option<Sides>,
}

/// The sets that a loop of flips gathers.
#[derive(Debug, Clone, Copy)]
struct Sides {
    heads: u16,
    tails: u16,
    called: bool,
}

impl Receipts {
    /// Each player of a loop flipped one coin, or had one flipped for them.
    pub(super) fn by_player(&mut self, heads: u16, tails: u16, protocol: ir::CoinProtocol) {
        self.players = Some(Sides {
            heads,
            tails,
            called: matches!(protocol, ir::CoinProtocol::Called),
        });
    }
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

/// Flip one coin in a visit of a loop. The result is 1 for heads or a win.
/// Only that visit can read it, so it is no receipt of the program.
pub(super) fn for_visit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    protocol: ir::CoinProtocol,
) -> Lowered<Register> {
    let player = super::players::lower_player(lowering, scope, player)?;
    let coins = scope.emitter.constant(1);
    let calls = calls(scope, player, protocol, 1);
    Ok(throw(scope, (player, coins), calls))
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
    let heads = throw(scope, (player, coins), calls);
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

/// Flip the coins and read the number of heads, or of flips won.
fn throw(
    scope: &mut Scope,
    (player, coins): (Register, Register),
    calls: Option<Vec<Register>>,
) -> Register {
    let kind = if calls.is_some() {
        ActionKind::FlipCalledCoins
    } else {
        ActionKind::FlipCoins
    };
    let mut inputs = vec![player, coins];
    inputs.extend(calls.into_iter().flatten());
    super::operation::apply(scope, kind, inputs, MAXIMUM_BOUNDED_ITEMS);
    captured(scope)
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

/// "Each player whose coin comes up tails": whether the player is one of them.
fn of_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::CoinCameUp {
        player: Some(player),
        outcome,
    } = condition
    else {
        return None;
    };
    let sides = scope.coins.players?;
    let (heads, called) = side(outcome);
    if called != sides.called {
        return Some(Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("no such outcome of this flip"),
        )));
    }
    let member = lowering.field("player", |lowering| {
        super::players::lower_player(lowering, scope, player)
    });
    Some(member.map(|member| {
        let tag = if heads { sides.heads } else { sides.tails };
        let players = super::receipt::load(scope, tag, ValueType::PlayerSet);
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::PlayerInSet,
            inputs: vec![member, players],
        });
        out
    }))
}

/// "If you win the flip", "if it comes up heads" and the same of one player's
/// coin.
pub(super) fn condition(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    if let Some(member) = of_player(lowering, scope, condition) {
        return Some(member);
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn latest_wins() -> ir::Expr {
        serde_json::from_value(json!({
            "kind": "CountCoinOutcomes",
            "args": {"source": "Latest", "outcome": "Won"}
        }))
        .unwrap()
    }

    #[test]
    fn called_flip_in_block_asks_before_flip_and_reads_its_receipt() {
        let mut scope = Scope::default();
        let mut lowering = Lowering::default();
        scope.result = Some(u32::MAX);
        scope.emitter.open_block();
        one(
            &mut lowering,
            &mut scope,
            &ir::PlayerRef::AbilityController,
            ir::CoinProtocol::Called,
        )
        .unwrap();
        let wins =
            super::super::values::lower_int(&mut lowering, &mut scope, &latest_wins()).unwrap();
        let operations = scope.emitter.close_block();
        let choice = operations
            .iter()
            .position(|op| matches!(op, Operation::Choose { .. }))
            .unwrap();
        let flip = operations
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::FlipCalledCoins,
                        ..
                    }
                )
            })
            .unwrap();
        let load = operations
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::LoadCapture {
                        out,
                        capture_tag: DIE_RESULT_CAPTURE
                    } if *out == wins
                )
            })
            .unwrap();
        assert!(choice < flip && flip < load);
        let Operation::Choose {
            out: answer,
            player,
            ..
        } = &operations[choice]
        else {
            unreachable!();
        };
        let Operation::ApplyAction { inputs, .. } = &operations[flip] else {
            unreachable!();
        };
        assert_eq!(inputs.len(), 3);
        assert_eq!(inputs[0], *player);
        assert_eq!(inputs[2], *answer);
        assert!(operations.iter().any(|op| matches!(
            op,
            Operation::ConstInt { out, value: 1 } if *out == inputs[1]
        )));
    }

    #[test]
    fn latest_wins_uses_the_most_recent_called_flip() {
        let mut scope = Scope::default();
        let mut lowering = Lowering::default();
        let expr = latest_wins();
        scope.result = Some(u32::MAX);
        one(
            &mut lowering,
            &mut scope,
            &ir::PlayerRef::AbilityController,
            ir::CoinProtocol::Called,
        )
        .unwrap();
        let first = super::super::values::lower_int(&mut lowering, &mut scope, &expr).unwrap();
        one(
            &mut lowering,
            &mut scope,
            &ir::PlayerRef::AbilityController,
            ir::CoinProtocol::Called,
        )
        .unwrap();
        let second = super::super::values::lower_int(&mut lowering, &mut scope, &expr).unwrap();
        assert_ne!(first, second);
        assert_eq!(
            scope
                .emitter
                .current_block()
                .iter()
                .filter(|op| matches!(
                    op,
                    Operation::LoadCapture {
                        capture_tag: DIE_RESULT_CAPTURE,
                        ..
                    }
                ))
                .count(),
            2
        );
    }

    #[test]
    fn latest_wins_requires_a_called_flip() {
        let mut scope = Scope::default();
        let mut lowering = Lowering::default();
        let expr = latest_wins();
        assert!(super::super::values::lower_int(&mut lowering, &mut scope, &expr).is_err());
        scope.result = Some(u32::MAX);
        one(
            &mut lowering,
            &mut scope,
            &ir::PlayerRef::AbilityController,
            ir::CoinProtocol::Uncalled,
        )
        .unwrap();
        assert!(super::super::values::lower_int(&mut lowering, &mut scope, &expr).is_err());
    }
}
