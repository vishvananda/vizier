//! "Pay any amount of life" while an ability resolves (rules 119.4, 118.3b
//! and 118.12). The payment is one amount choice from 0 to the payer's life
//! total. Later instructions read the amount as "that many" or "the life paid
//! this way".
use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::{self, Payment};
use oracle_ir_grammar::model::ir;
use vizier_rules::{Register, ValueType};

/// The amount of life that the open payment took.
#[derive(Debug, Clone, Copy)]
pub(super) struct LifePaid {
    /// The result that later instructions name.
    pub(super) receipt: Option<u32>,
    /// The integer parameter that the resolution binds.
    pub(super) amount: Register,
}

/// "You may pay any amount of life. If you do, ...". `None` when the offered
/// cost is another one.
pub(super) fn offered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
    sole: bool,
) -> Option<Lowered<()>> {
    let [ir::CostPart::PlayerAction { player, body }] = pair.cost.parts.as_slice() else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::PayAnyAmount {
                    actor,
                    resource: ir::PaidResource::Life,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let gap = if !matches!(player, ir::PlayerRef::AbilityController)
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
        || !controller(actor)
    {
        Some("any amount of life paid by another player")
    } else if !pair.optional || pair.negated || !pair.otherwise.instructions.is_empty() {
        Some("any amount of life without an if-you-do consequence")
    } else if !sole {
        Some("any amount of life after another instruction")
    } else {
        opening_gap(scope)
    };
    Some(match gap {
        Some(gap) => Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap))),
        None => offer(lowering, scope, operation, pair),
    })
}

fn offer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Lowered<()> {
    scope.life_paid = Some(LifePaid {
        receipt: Some(pair.receipt),
        amount: scope.emitter.parameter(ValueType::Int),
    });
    let consequence = flow::payment_effect(lowering, scope, operation, pair.then, false, false);
    scope.life_paid = None;
    consequence?;
    sole_number(lowering, scope, "Operation", operation)?;
    pay(scope, true);
    Ok(())
}

/// The instruction "pay any amount of life", which the player must perform.
/// The rest of the program reads the amount.
pub(super) fn mandatory(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    let gap = if controller(actor) {
        opening_gap(scope)
    } else {
        Some("any amount of life paid by another player")
    };
    if let Some(gap) = gap {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)));
    }
    scope.life_paid = Some(LifePaid {
        receipt: scope.result,
        amount: scope.emitter.parameter(ValueType::Int),
    });
    scope.life_payment_open = true;
    pay(scope, false);
    Ok(())
}

/// Check the program that follows a mandatory payment, at each end of a
/// sequence that no block holds.
pub(super) fn close(lowering: &mut Lowering, scope: &mut Scope, program: &ir::Program) -> bool {
    if !scope.life_payment_open || !scope.emitter.at_root() {
        return false;
    }
    if flow::unsupported_in_branch(scope.emitter.current_block()).is_some()
        || scope.object_choice.is_some()
        || scope.controller_sacrifice.is_some()
        || scope.number_choice.is_some()
    {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("decision after a paid amount of life"),
        );
        return true;
    }
    sole_number(lowering, scope, "Program", program).is_err()
}

fn controller(actor: &ir::PlayerSet) -> bool {
    matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController))
}

/// The payment opens the resolution of an ability.
pub(super) fn opening_gap(scope: &Scope) -> Option<&'static str> {
    match scope.resolution {
        Resolution::Spell => Some("any amount of life paid by a spell"),
        Resolution::Other => Some("any amount of life paid inside a mode"),
        Resolution::Activated | Resolution::Triggered => {
            if scope.optional_resolution {
                Some("any amount of life paid by an optional ability")
            } else if scope.payment.is_some()
                || scope.number_choice.is_some()
                || !scope.emitter.body_is_empty()
            {
                Some("any amount of life after another instruction")
            } else {
                None
            }
        }
    }
}

/// The resolution binds the chosen amount to the integer parameter, so the
/// amount must be the only one.
fn sole_number<T: serde::Serialize>(
    lowering: &mut Lowering,
    scope: &Scope,
    name: &'static str,
    node: &T,
) -> Lowered<()> {
    let integers = scope
        .emitter
        .parameters()
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Int)
        .count();
    if integers == 1 {
        Ok(())
    } else {
        Err(lowering.refuse(
            name,
            node,
            NodeCapability::Engine("a paid amount of life beside another number of the event"),
        ))
    }
}

fn pay(scope: &mut Scope, optional: bool) {
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::AnyLife { optional },
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
}
