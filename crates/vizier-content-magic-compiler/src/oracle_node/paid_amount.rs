//! "Pay any amount of" energy, mana or life while a spell or an ability
//! resolves (rules 107.14, 118.3, 118.12 and 119.4). The payer names one
//! number that they can pay, and then makes one payment. Later instructions
//! read that number as "that much" or "paid this way".
//!
//! The mana that a player pays is the number itself, so that payment is the
//! ordinary payment of any amount.
//!
//! "You may pay {1}{W} any number of times" is one payment of that cost as many
//! times as the payer gives mana for, and "pay one or more {E}" is one number
//! of at least one (rules 118.3, 118.12 and 601.2f).
//!
//! Work: one choice and one payment.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, DecisionKind, GATHERED_AMOUNT_CAPTURE,
    GATHERED_PLAYERS_CAPTURE, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Operation,
    ProposalKind, QueryKind, Register, SelectorKind, TALLIED_PLAYERS_CAPTURE, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::accepted_payment::{self, branch_on, consequence, pay_energy};
use super::flow::{self, Payment};
use super::{
    choose, filter, join_forces, life_payment, objects, operation, players, receipt, values,
};

/// Lower a payment of an amount that the controller chooses. `None` is a
/// payment that another path owns: the payment of another player, and the
/// payment of life that opens the resolution of an ability.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::Operation,
    actor: &ir::PlayerSet,
    resource: ir::PaidResource,
) -> Option<Lowered<()>> {
    if !matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController)) {
        return None;
    }
    let resolves = match scope.resolution {
        Resolution::Spell | Resolution::Triggered => true,
        Resolution::Activated => lowering.stack_activation || scope.bindings.announces(),
        Resolution::Other => false,
    };
    if !resolves || scope.loop_player.is_some() {
        return None;
    }
    if matches!(resource, ir::PaidResource::Life) && life_payment::opening_gap(scope).is_none() {
        return None;
    }
    // A later instruction has no name for a payment without a result.
    let Some(result) = scope.result.filter(|result| *result != u32::MAX) else {
        return Some(Err(lowering.refuse(
            "Operation",
            printed,
            NodeCapability::Engine("no result of this payment"),
        )));
    };
    let payer = scope.controller();
    let amount = match resource {
        ir::PaidResource::Energy => {
            let amount = ask(scope, payer, SelectorKind::EnergyAmountOptions);
            let holder = objects::as_target(scope, payer);
            pay_energy(scope, holder, amount);
            amount
        }
        ir::PaidResource::Life => {
            let amount = ask(scope, payer, SelectorKind::LifeAmountOptions);
            let lost = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::CheckedNegate {
                out: lost,
                input: amount,
            });
            operation::propose(
                scope,
                ProposalKind::LifeChange,
                Capability::LifeChangeProposal,
                &[payer, lost],
            );
            amount
        }
        ir::PaidResource::Mana => {
            if scope.emitter.declares_capture(GATHERED_AMOUNT_CAPTURE) {
                return Some(Err(lowering.refuse(
                    "Operation",
                    printed,
                    NodeCapability::Engine("two payments of any amount of mana in one program"),
                )));
            }
            scope.emitter.capture(CaptureSpec {
                tag: GATHERED_AMOUNT_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            });
            join_forces::pay_any(scope, payer, Vec::new(), None);
            let amount = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::LoadCapture {
                out: amount,
                capture_tag: GATHERED_AMOUNT_CAPTURE,
            });
            amount
        }
    };
    scope.paid_amounts.insert(result, amount);
    Some(Ok(()))
}

/// Repeated costs use a single payment, with the result in whole units.
/// "Sacrifice a permanent" paid up to a number of times. The payer chooses
/// at most that many permanents and sacrifices them together, so the number
/// of times is the number of permanents. `None` is another cost.
pub(super) fn repeated(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::PayRepeatedly {
        player: ir::PlayerRef::AbilityController,
        cost,
        at_most,
    } = printed
    else {
        return None;
    };
    let resolves = match scope.resolution {
        Resolution::Spell | Resolution::Triggered => true,
        Resolution::Activated => lowering.stack_activation || scope.bindings.announces(),
        Resolution::Other => false,
    };
    if !resolves || scope.loop_player.is_some() {
        return None;
    }
    let result = scope.result.filter(|result| *result != u32::MAX)?;
    if let ([ir::CostPart::Mana(symbols)], ir::Expr::Constant(maximum)) =
        (cost.parts.as_slice(), at_most)
    {
        let maximum = u16::try_from(*maximum).ok()?;
        if maximum == 0 || scope.emitter.declares_capture(GATHERED_AMOUNT_CAPTURE) {
            return None;
        }
        if symbols
            .iter()
            .any(|symbol| matches!(symbol, ir::ManaSymbol::X))
        {
            return None;
        }
        let unit = accepted_payment::fixed_mana(scope, symbols)?;
        let payer = scope.controller();
        let bound = scope.emitter.constant(i64::from(maximum));
        scope.emitter.capture(CaptureSpec {
            tag: GATHERED_AMOUNT_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        });
        join_forces::pay_times(scope, payer, unit, Some(bound));
        let amount = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::LoadCapture {
            out: amount,
            capture_tag: GATHERED_AMOUNT_CAPTURE,
        });
        scope.paid_amounts.insert(result, amount);
        scope.repeated_mana = Some((result, maximum));
        return Some(Ok(()));
    }
    let [
        ir::CostPart::Sacrifice {
            objects,
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    Some(sacrifices(lowering, scope, result, objects, at_most))
}

fn sacrifices(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
    printed: &ir::ObjectSet,
    at_most: &ir::Expr,
) -> Lowered<()> {
    let at_most = lowering.field("at_most", |lowering| {
        values::nonnegative(lowering, scope, at_most)
    })?;
    let permanents = lowering.field("cost", |lowering| {
        objects::lower_objects(lowering, scope, printed)
    })?;
    let objects::Objects::Set(permanents, maximum) = permanents else {
        return Err(lowering.refuse(
            "ObjectSet",
            printed,
            NodeCapability::Engine("no repeated sacrifice of one object"),
        ));
    };
    // A player sacrifices only a permanent that they control (rule 701.21a).
    let controller = scope.controller();
    let own = filter::Filter {
        predicate: Some(ObjectPredicate::ControlledBy(0)),
        inputs: vec![filter::Input::Register(controller)],
        zone: None,
    };
    let candidates = objects::select_matching(lowering, scope, permanents, maximum, own)?;
    let chosen = choose::select_counted(scope, controller, candidates, at_most, false);
    operation::apply(
        scope,
        ActionKind::BatchSacrifice,
        vec![chosen],
        MAXIMUM_BOUNDED_ITEMS,
    );
    let paid = values::query_int(scope, QueryKind::ObjectSetSize, chosen);
    scope.paid_amounts.insert(result, paid);
    Ok(())
}

/// "You may pay [cost] any number of times" and "you may pay one or more
/// {E}", with what follows if the player paid. The consequence reads the
/// number of times or of counters. `None` is another offer.
fn chosen_times(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::Operation,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    let [part] = pair.cost.parts.as_slice() else {
        return None;
    };
    let unit = if let ir::CostPart::ManaAnyNumberOfTimes(symbols) = part {
        Some(symbols)
    } else if matches!(part, ir::CostPart::EnergyOneOrMore) {
        None
    } else {
        return None;
    };
    let resolves = match scope.resolution {
        Resolution::Spell | Resolution::Triggered => true,
        Resolution::Activated => lowering.stack_activation || scope.bindings.announces(),
        Resolution::Other => false,
    };
    if !resolves
        || scope.loop_player.is_some()
        || !pair.optional
        || pair.negated
        || !pair.otherwise.instructions.is_empty()
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
    {
        return None;
    }
    let refuse = |lowering: &mut Lowering, gap| {
        Some(Err(lowering.refuse(
            "Operation",
            printed,
            NodeCapability::Engine(gap),
        )))
    };
    let (accepted, amount) = if let Some(symbols) = unit {
        if scope.emitter.declares_capture(GATHERED_AMOUNT_CAPTURE) {
            return refuse(
                lowering,
                "two payments of any amount of mana in one program",
            );
        }
        let Some(symbols) = accepted_payment::fixed_mana(scope, symbols) else {
            return refuse(lowering, "a repeated payment of this mana");
        };
        scope.emitter.capture(CaptureSpec {
            tag: GATHERED_AMOUNT_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        });
        let payer = scope.controller();
        let accepted = join_forces::pay_times(scope, payer, symbols, None);
        let amount = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::LoadCapture {
            out: amount,
            capture_tag: GATHERED_AMOUNT_CAPTURE,
        });
        (accepted, amount)
    } else {
        let payer = scope.controller();
        let amount = ask(scope, payer, SelectorKind::EnergyAmountOptions);
        let one = scope.emitter.constant(1);
        let accepted = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out: accepted,
            comparison: IntegerComparison::GreaterThanOrEqual,
            left: amount,
            right: one,
        });
        (accepted, amount)
    };
    scope.paid_amounts.insert(pair.receipt, amount);
    Some(branch_on(
        lowering,
        scope,
        accepted,
        |lowering, scope| {
            if unit.is_none() {
                let payer = scope.controller();
                let holder = objects::as_target(scope, payer);
                pay_energy(scope, holder, amount);
            }
            consequence(lowering, scope, "then", pair.then)
        },
        |_, _| Ok(()),
    ))
}

/// "You may pay any amount of {E}. If you do, ...". A payment of zero is a
/// payment (rule 118.5), so the consequence follows every answer and reads
/// the number. `None` is another offer.
pub(super) fn offered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::Operation,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    if let Some(result) = chosen_times(lowering, scope, printed, pair) {
        return Some(result);
    }
    let [ir::CostPart::PlayerAction { player, body }] = pair.cost.parts.as_slice() else {
        return None;
    };
    let [ir::Instruction::Effect { result, operation }] = body.instructions.as_slice() else {
        return None;
    };
    let ir::Operation::PayAnyAmount {
        actor,
        resource: resource @ ir::PaidResource::Energy,
    } = operation
    else {
        return None;
    };
    if !matches!(player, ir::PlayerRef::AbilityController)
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
        || pair.negated
        || !pair.otherwise.instructions.is_empty()
    {
        return None;
    }
    let outer = scope.result.replace(result.0);
    let lowered = lower(lowering, scope, operation, actor, *resource);
    scope.result = outer;
    Some(match lowered? {
        Ok(()) => {
            if let Some(amount) = scope.paid_amounts.get(&result.0).copied() {
                scope.paid_amounts.insert(pair.receipt, amount);
            }
            flow::payment_effect(lowering, scope, printed, pair.then, false, false)
        }
        Err(refused) => Err(refused),
    })
}

/// One choice of a number that the payer can pay.
fn ask(scope: &mut Scope, payer: Register, selector: SelectorKind) -> Register {
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let amount = scope.emitter.register(ValueType::Int);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector,
        inputs: Vec::new(),
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::Choose {
        out: amount,
        player: payer,
        options,
        kind: DecisionKind::Branch,
        continuation_slot,
        maximum: 1,
    });
    amount
}

/// "Starting with you, each player may pay any amount of life": each player in
/// turn names a number and pays that much life (rules 101.4 and 119.4). The
/// loop keeps the amount of each player: a later instruction reads it as what
/// "they paid this way". `None` is another loop.
///
/// Work: one choice and one payment for each player.
pub(super) fn in_turn(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    let ir::Instruction::ForEachPlayer {
        players: domain,
        binding,
        starting_with: Some(ir::PlayerRef::AbilityController),
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    let result = life_of_each(binding, body)?;
    Some(tallied(lowering, scope, instruction, domain, result))
}

/// The result of a body that is only the payment of any amount of life by the
/// visited player.
pub(super) fn life_of_each(binding: &ir::LoopBinding, body: &ir::Program) -> Option<u32> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::PayAnyAmount {
                    actor: ir::PlayerSet::One(ir::PlayerRef::Bound(payer)),
                    resource: ir::PaidResource::Life,
                },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (payer.0 == binding.0 && result.0 != u32::MAX).then_some(result.0)
}

fn tallied(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    result: u32,
) -> Lowered<()> {
    let resolves = matches!(scope.resolution, Resolution::Spell | Resolution::Triggered);
    let kept = scope.emitter.declares_capture(TALLIED_PLAYERS_CAPTURE);
    if !resolves || scope.loop_player.is_some() || kept {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("two amounts kept for each player in one program"),
        ));
    }
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    let pass = if scope.restartable {
        let Some(tag) =
            receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
            ));
        };
        Some(tag)
    } else {
        None
    };
    scope.emitter.capture(CaptureSpec {
        tag: TALLIED_PLAYERS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::PlayerSet,
    });
    let first = scope.controller();
    let order = scope.emitter.register(ValueType::PlayerSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: order,
        selector: SelectorKind::PlayersInTurnOrderFrom,
        inputs: vec![first],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    players::each_player_with_order(
        scope,
        visited,
        players::Timing::TurnOrder,
        Some(order),
        |scope, player| {
            let amount = ask(scope, player, SelectorKind::LifeAmountOptions);
            let lost = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::CheckedNegate {
                out: lost,
                input: amount,
            });
            operation::propose(
                scope,
                ProposalKind::LifeChange,
                Capability::LifeChangeProposal,
                &[player, lost],
            );
            let paid = scope.emitter.register(ValueType::PlayerSet);
            scope.emitter.require(Capability::StateQuery);
            scope.emitter.push(Operation::Query {
                out: paid,
                kind: QueryKind::PlayerCopies,
                inputs: vec![player, amount],
            });
            scope.emitter.push(Operation::Capture {
                capture_tag: TALLIED_PLAYERS_CAPTURE,
                value: paid,
            });
            if let Some(tag) = pass {
                let none = scope.emitter.constant(0);
                let payer = scope.emitter.register(ValueType::Bool);
                scope.emitter.push(Operation::CompareInt {
                    out: payer,
                    comparison: IntegerComparison::GreaterThan,
                    left: amount,
                    right: none,
                });
                scope.emitter.open_block();
                scope.emitter.push(Operation::Capture {
                    capture_tag: tag,
                    value: player,
                });
                let then_operations = scope.emitter.close_block();
                scope.emitter.push(Operation::If {
                    condition: payer,
                    then_operations,
                    else_operations: Vec::new(),
                });
            }
        },
    );
    scope.tallied_payment = Some(result);
    scope.paid_this_pass = pass;
    Ok(())
}
