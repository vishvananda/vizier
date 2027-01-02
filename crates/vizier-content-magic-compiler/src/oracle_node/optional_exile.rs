//! "Look at target opponent's hand. You may exile a nonland card from it."
//! Oracle IR gives the "may" as an optional payment of the look, the choice
//! and the exile, followed by a test of that payment. Nothing asks a separate
//! question: to exile no card is to choose none (rule 609.3), and each
//! instruction that follows names only the exiled card, so it does nothing
//! without one.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::flow::Payment;

/// The instructions of the offer, with a choice of up to one card.
fn offered(pair: &Payment<'_>) -> Option<Vec<ir::Instruction>> {
    if !pair.optional
        || pair.negated
        || !pair.otherwise.instructions.is_empty()
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
    {
        return None;
    }
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = pair.cost.parts.as_slice()
    else {
        return None;
    };
    let [
        look @ ir::Instruction::Effect {
            operation: ir::Operation::LookAt { .. },
            ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseObjects {
                    player,
                    objects,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
            result: chosen,
        },
        exile @ ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects: ir::ObjectSet::Selected(moved),
                    destination: ir::MovementDestination::Exile { .. },
                    ..
                },
            result: arrived,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    // Each consequence is an effect of the exiled card alone.
    let follows = pair.then.instructions.iter().all(|instruction| {
        matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateContinuousEffect {
                    duration: ir::Duration::WhileExiled(ir::ObjectRef::Result { result, .. }),
                    ..
                },
                ..
            } if result.0 == arrived.0
        )
    });
    if moved.0 != chosen.0 || !follows {
        return None;
    }
    let choice = ir::Instruction::Effect {
        operation: ir::Operation::ChooseObjects {
            player: player.clone(),
            objects: objects.clone(),
            count: ir::Count::UpTo(ir::Expr::Constant(1)),
            constraints: constraints.clone(),
        },
        result: chosen.clone(),
    };
    let mut steps = vec![look.clone(), choice, exile.clone()];
    steps.extend(pair.then.instructions.iter().cloned());
    Some(steps)
}

/// `None` is another payment.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    let mut program = pair.then.clone();
    program.instructions = offered(pair)?;
    Some(lowering.field("then", |lowering| {
        super::body::lower_program(lowering, scope, &program)
    }))
}
