//! Coin flips as receipts (rule 705). One engine action flips the coins and
//! captures the number of heads; a later condition or amount reads that value,
//! so a flip needs no special place among the instructions. A flip that a
//! player calls is an action of its own: it records the winner, and the player
//! wins on heads, because no call changes the chance.
//!
//! The linked resolution of `called_flip` keeps the one form it owns: the
//! first and last flip of an ability, whose outcomes need no decision.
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
    /// The next instruction is the whole payoff of the flip being lowered.
    final_payoff: bool,
    /// The whole payoff of the series being lowered puts counters.
    counter_series: bool,
}

#[derive(Debug, Clone, Copy)]
struct Flip {
    heads: Register,
    coins: Register,
    single: bool,
    called: bool,
}

impl Receipts {
    /// Note whether the rest of the sequence is one final branch on this flip
    /// that holds only effects. The linked resolution can run only that.
    pub(super) fn observe(&mut self, current: &ir::Instruction, rest: &[ir::Instruction]) {
        self.counter_series = matches!(
            rest,
            [ir::Instruction::Effect {
                operation: ir::Operation::PutCounters { .. },
                ..
            }]
        );
        let ir::Instruction::Effect { result, .. } = current else {
            self.final_payoff = false;
            return;
        };
        self.final_payoff = matches!(
            rest,
            [ir::Instruction::If {
                condition: ir::Condition::CoinFlip { result: read, .. },
                then,
                otherwise,
            }] if read.0 == result.0
                && then.instructions.iter().chain(&otherwise.instructions).all(|instruction| {
                    matches!(
                        instruction,
                        ir::Instruction::Effect { operation, .. }
                            if !matches!(operation, ir::Operation::PayCost { .. })
                                && !destroys_event_object(operation)
                    )
                })
        );
    }

    pub(super) fn final_payoff(&self) -> bool {
        self.final_payoff
    }

    /// The linked resolution pays counters for the wins of a series. Every
    /// other series is a receipt that ordinary instructions read.
    pub(super) fn counter_series(&self) -> bool {
        self.counter_series
    }
}

/// "Destroy that creature": the linked resolution binds its source and one
/// target only, so it cannot name an object of the event.
fn destroys_event_object(operation: &ir::Operation) -> bool {
    matches!(
        operation,
        ir::Operation::Destroy {
            objects: ir::ObjectSet::One(ir::ObjectRef::Damage(..) | ir::ObjectRef::EventSubject),
            ..
        }
    )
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
    flip(scope, (player, coins), protocol, true);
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
    let coins = super::values::lower_int(lowering, scope, count)?;
    flip(scope, (player, coins), protocol, single);
    Ok(())
}

/// "Flip a coin until you lose a flip" (rule 705). The player calls each flip
/// and wins it on heads. The capture is the number of flips won.
pub(super) fn until_loss(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
) -> Lowered<()> {
    let player = super::players::lower_single_player(lowering, scope, players)?;
    super::operation::apply(
        scope,
        ActionKind::FlipUntilLoss,
        vec![player],
        MAXIMUM_BOUNDED_ITEMS,
    );
    let wins = captured(scope);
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

/// A flip without a result has no later reader. It still happens, and its
/// winner is recorded (rule 705.2).
fn flip(
    scope: &mut Scope,
    (player, coins): (Register, Register),
    protocol: ir::CoinProtocol,
    single: bool,
) {
    let called = matches!(protocol, ir::CoinProtocol::Called);
    let kind = if called {
        ActionKind::FlipCalledCoins
    } else {
        ActionKind::FlipCoins
    };
    super::operation::apply(scope, kind, vec![player, coins], MAXIMUM_BOUNDED_ITEMS);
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
