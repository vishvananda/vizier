//! "Look at target opponent's hand. You may exile a nonland card from it."
//! Oracle IR gives the "may" as an optional payment of the look, the choice
//! and the exile, followed by a test of that payment. Nothing asks a separate
//! question: to exile no card is to choose none (rule 609.3), and each
//! instruction that follows names only the exiled card, so it does nothing
//! without one.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};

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

/// "You may exile a card from a graveyard", where a later instruction names
/// the exiled card. To decline is to choose none, and the move at the level
/// of its readers reports what it brought (rule 400.7j). `None` is another
/// program.
pub(super) fn offered_move(program: &ir::Program) -> Option<ir::Program> {
    if let Some(copy) = offered_copy(program) {
        return Some(copy);
    }
    let instructions = &program.instructions;
    instructions
        .iter()
        .enumerate()
        .find_map(|(index, instruction)| {
            let (choice, exile, moved) = offer_of_one(instruction)?;
            let later = &instructions[index + 1..];
            if !later.iter().any(|reader| names_result(reader, moved)) {
                return None;
            }
            let mut flat = program.clone();
            flat.instructions.splice(index..=index, [choice, exile]);
            Some(flat)
        })
}

/// The choice of up to one card, the exile of it and the result of the exile.
fn offer_of_one(instruction: &ir::Instruction) -> Option<(ir::Instruction, ir::Instruction, u32)> {
    let ir::Instruction::Optional {
        decider: ir::PlayerRef::AbilityController,
        body,
    } = instruction
    else {
        return None;
    };
    let [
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
                    objects: ir::ObjectSet::Selected(selected),
                    destination: ir::MovementDestination::Exile { .. },
                    ..
                },
            result: moved,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    // Only a card of a public zone: a player can always fail to find a
    // card of a hidden one.
    let public = matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                ..
            },
            ..
        }
    );
    if selected.0 != chosen.0 || !public {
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
    Some((choice, exile.clone(), moved.0))
}

/// "You may have it become a copy of a card exiled with it": the choice of the
/// card and the copy of what was chosen. A copy of no card is no change.
fn offered_copy(program: &ir::Program) -> Option<ir::Program> {
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        },
        ir::Instruction::If {
            condition: ir::Condition::Outcome(ir::PriorOutcome::CostPaid),
            then,
            otherwise,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [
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
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        copy @ ir::Instruction::Effect {
            operation: ir::Operation::CreateContinuousEffect { changes, .. },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    let copies = matches!(
        changes.as_slice(),
        [ir::Change::CopyOf {
            object: ir::ObjectRef::Result { result, .. },
            ..
        }] if result.0 == chosen.0
    );
    if !otherwise.instructions.is_empty() || !copies {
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
    let mut flat = program.clone();
    flat.instructions = vec![choice, copy.clone()];
    Some(flat)
}

fn names_result(instruction: &ir::Instruction, result: u32) -> bool {
    struct Read(u32, bool);
    impl Visitor for Read {
        fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
            if let ir::ObjectRef::Result { result, .. } = object {
                self.1 |= result.0 == self.0;
            }
            !self.1
        }
    }
    let mut read = Read(result, false);
    instruction.walk(&mut read);
    read.1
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
