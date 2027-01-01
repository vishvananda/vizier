//! Payments whose payer chooses the amount of mana.
//!
//! "Starting with you, each player may pay any amount of mana" (join forces):
//! in turn order each player pays the mana they choose, also none, and the
//! loop gathers the total. The instructions that follow read that total.
//!
//! "You may pay {X}. If you do, ... X can't be greater than ...": the payer
//! chooses X up to the bound while paying (rules 107.3f and 118.12), and the
//! consequence reads the paid amount as X.
//!
//! Work: one visit of each player and one payment in each visit.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, CaptureKind, CaptureSpec, GATHERED_AMOUNT_CAPTURE, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, ManaCostOperand, ManaCostSymbol, Operation, Register, SelectorKind,
    ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::Payment;
use super::flow::accepted_payment::{self, branch_on, consequence};
use super::{players, receipt, values};

/// Lower a loop whose players pay any amount of mana. The result is `None`
/// for another loop.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    let ir::Instruction::ForEachPlayer {
        players: domain,
        binding,
        starting_with: Some(first),
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    let result = paid_by(body, binding.0)?;
    Some(gather(
        lowering,
        scope,
        instruction,
        (domain, first, result),
    ))
}

/// The result of the payment, if the body is one payment of any amount of
/// mana by the visited player. Paying none declines, so "may" adds nothing.
fn paid_by(body: &ir::Program, binding: u32) -> Option<u32> {
    let [instruction] = body.instructions.as_slice() else {
        return None;
    };
    let instruction = if let ir::Instruction::Optional {
        decider: ir::PlayerRef::Bound(decider),
        body,
    } = instruction
    {
        let [inner] = body.instructions.as_slice() else {
            return None;
        };
        (decider.0 == binding).then_some(inner)?
    } else {
        instruction
    };
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayAnyAmount {
                actor: ir::PlayerSet::One(ir::PlayerRef::Bound(actor)),
                resource: ir::PaidResource::Mana,
            },
    } = instruction
    else {
        return None;
    };
    (actor.0 == binding).then_some(result.0)
}

fn gather(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    (domain, first, result): (&ir::PlayerSet, &ir::PlayerRef, u32),
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap)))
    };
    if !matches!(domain, ir::PlayerSet::All) {
        return refuse(lowering, "payment of any amount by some players");
    }
    if !matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) || scope.loop_player.is_some()
        || scope.willing.is_some()
    {
        return refuse(lowering, "payment of any amount outside a resolution");
    }
    if scope.emitter.declares_capture(GATHERED_AMOUNT_CAPTURE) {
        return refuse(lowering, "two gathered amounts in one program");
    }
    let first = lowering.field("starting_with", |lowering| {
        players::lower_player(lowering, scope, first)
    })?;
    let order = scope.emitter.register(ValueType::PlayerSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: order,
        selector: SelectorKind::PlayersInTurnOrderFrom,
        inputs: vec![first],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.capture(CaptureSpec {
        tag: GATHERED_AMOUNT_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    let item = scope.emitter.register(ValueType::Player);
    scope.emitter.open_block();
    pay_any(scope, item, Vec::new(), None);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: order,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    scope.joined_payment = Some(result);
    Ok(())
}

/// Ask `payer` for any amount of mana, at most `maximum`. The result says
/// whether they paid.
pub(super) fn pay_any(
    scope: &mut Scope,
    payer: Register,
    symbols: Vec<ManaCostSymbol>,
    maximum: Option<Register>,
) -> Register {
    let paid = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::CostPayment);
    scope.emitter.push(Operation::PayCost {
        out: paid,
        cost: ManaCostOperand {
            symbols,
            generic: maximum,
            mandatory: false,
            of: None,
            less: 0,
            any: true,
            repeated: false,
        },
        payer,
    });
    paid
}

/// Ask `payer` to pay `unit` any whole number of times in one payment. The
/// result says whether they paid; the number of times joins the gathered
/// amount.
pub(super) fn pay_times(
    scope: &mut Scope,
    payer: Register,
    unit: Vec<ManaCostSymbol>,
    maximum: Option<Register>,
) -> Register {
    let paid = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::CostPayment);
    scope.emitter.push(Operation::PayCost {
        out: paid,
        cost: ManaCostOperand {
            symbols: unit,
            generic: maximum,
            mandatory: false,
            of: None,
            less: 0,
            any: false,
            repeated: true,
        },
        payer,
    });
    paid
}

/// Lower an optional payment of {X} with a greatest value. The result is
/// `None` for another cost.
pub(super) fn bounded(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    let [
        ir::CostPart::ManaXBounded {
            mana,
            comparison: ir::Comparison::LessOrEqual,
            value,
        },
    ] = pair.cost.parts.as_slice()
    else {
        return None;
    };
    Some(in_place(
        lowering,
        scope,
        operation,
        pair,
        (mana, Some(value)),
    ))
}

/// Lower an optional payment of {X} without a greatest value that no
/// resolution stage holds. The caller checked the one part of the cost.
pub(super) fn offered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Lowered<()> {
    let [ir::CostPart::ManaWithX { mana, x: None }] = pair.cost.parts.as_slice() else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    in_place(lowering, scope, operation, pair, (mana, None))
}

/// "You may pay {X}{R}. If you do, ...": one payment of the fixed mana and any
/// amount more, which is X (rules 107.3f, 118.3 and 118.12). The consequence
/// reads that amount.
fn in_place(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
    (mana, maximum): (&[ir::ManaSymbol], Option<&ir::Expr>),
) -> Lowered<()> {
    let fixed = mana
        .iter()
        .filter(|symbol| !matches!(symbol, ir::ManaSymbol::X))
        .cloned()
        .collect::<Vec<_>>();
    let gap = if fixed.len() + 1 != mana.len() {
        Some("offered X that is paid more than once")
    } else if !pair.optional || pair.negated || !pair.otherwise.instructions.is_empty() {
        Some("offered X without an if-you-do consequence")
    } else if !matches!(pair.player, ir::PlayerRef::AbilityController) {
        Some("offered X paid by another player")
    } else if !matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) || scope.loop_player.is_some()
        || scope.variable_x
        || scope.bindings.announced_x.is_some()
        || scope.emitter.declares_capture(GATHERED_AMOUNT_CAPTURE)
    {
        Some("offered X beside another X or amount")
    } else {
        None
    };
    if let Some(gap) = gap {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)));
    }
    let maximum = maximum
        .map(|value| {
            lowering.field("cost", |lowering| {
                values::nonnegative(lowering, scope, value)
            })
        })
        .transpose()?;
    scope.emitter.capture(CaptureSpec {
        tag: GATHERED_AMOUNT_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    let controller = scope.controller();
    if fixed.is_empty() {
        let accepted = pay_any(scope, controller, Vec::new(), maximum);
        let spent = receipt::load(scope, GATHERED_AMOUNT_CAPTURE, ValueType::Int);
        return branch_on(
            lowering,
            scope,
            accepted,
            |lowering, scope| with_x(lowering, scope, pair, spent),
            |_, _| Ok(()),
        );
    }
    // The fixed mana and X are one payment: a player who cannot pay all of it
    // pays no part (rule 118.3).
    if maximum.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a greatest X beside other mana"),
        ));
    }
    let Some(symbols) = accepted_payment::fixed_mana(scope, &fixed) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("offered X beside mana of this kind"),
        ));
    };
    let accepted = pay_any(scope, controller, symbols, None);
    let spent = receipt::load(scope, GATHERED_AMOUNT_CAPTURE, ValueType::Int);
    branch_on(
        lowering,
        scope,
        accepted,
        |lowering, scope| with_x(lowering, scope, pair, spent),
        |_, _| Ok(()),
    )
}

/// The consequence reads the paid amount as X.
fn with_x(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    spent: Register,
) -> Lowered<()> {
    scope.variable_x = true;
    scope.bindings.announced_x = Some(spent);
    scope.offered_x = Some(pair.receipt);
    let lowered = consequence(lowering, scope, "then", pair.then);
    scope.variable_x = false;
    scope.bindings.announced_x = None;
    scope.offered_x = None;
    lowered
}

/// The mana that the joined payments of `result` spent, if this program has
/// them.
pub(super) fn total(scope: &mut Scope, result: u32) -> Option<Register> {
    (scope.joined_payment == Some(result))
        .then(|| receipt::load(scope, GATHERED_AMOUNT_CAPTURE, ValueType::Int))
}

#[cfg(test)]
#[path = "offered_x_created_tests.rs"]
mod offered_x_created_tests;
