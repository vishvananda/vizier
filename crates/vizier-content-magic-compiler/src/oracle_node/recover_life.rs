//! A recover cost that is not mana (rules 702.59a and 118.3).
//!
//! The offer and both results are ordinary instructions, so the payment
//! owner reads the amount and tests that it can be paid as the ability
//! resolves. A payment returns the card to the hand, and else it is exiled.
use oracle_ir_grammar::model::ir;
use vizier_rules::{Program, ProgramKind};

use super::bindings::{Bindings, Resolution, Scope};
use super::body::lower_program;
use super::context::{Lowered, Lowering};

fn step(operation: ir::Operation) -> ir::Instruction {
    ir::Instruction::Effect {
        result: ir::ResultId(1),
        operation,
    }
}

fn move_source(destination: ir::MovementDestination) -> ir::Program {
    ir::Program {
        instructions: vec![step(ir::Operation::Move {
            destination,
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            qualifiers: Vec::new(),
        })],
    }
}

pub(super) fn program(lowering: &mut Lowering, cost: &ir::Cost) -> Lowered<Program> {
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let instructions = vec![
        step(ir::Operation::PayCost {
            player: ir::PlayerRef::AbilityController,
            cost: cost.clone(),
            optional: true,
        }),
        ir::Instruction::If {
            condition: ir::Condition::PaymentChosen(ir::ResultId(1)),
            then: move_source(ir::MovementDestination::OwnersHand(
                ir::CardArrival::default(),
            )),
            otherwise: move_source(ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival: ir::ExileArrival::default(),
            }),
        },
    ];
    lower_program(lowering, &mut scope, &ir::Program { instructions })?;
    Ok(scope.emitter.finish(ProgramKind::TriggerResolution))
}
