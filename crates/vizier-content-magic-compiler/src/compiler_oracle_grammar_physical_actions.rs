//! Match the physical flip, its completion receipt, and the contacted permanents.

use oracle_ir_grammar::model::ir;

use crate::ability_spec::ordinary_activation;
use crate::{ManaCostExpr, ManaSymbol};

use super::{Lowered, single_operation};

pub(super) fn deterministic_flip(body: &ir::Program) -> Option<Lowered> {
    let [
        ir::Instruction::If {
            condition:
                ir::Condition::ObjectMatches {
                    object: ir::ObjectRef::Source,
                    filter:
                        ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield)),
                },
            then,
            otherwise,
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Destroy {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    regeneration: true,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            result: ir::ResultId(flip_result),
            operation:
                ir::Operation::PerformPhysicalAction {
                    actor: ir::PlayerRef::AbilityController,
                    action:
                        ir::PhysicalAction::FlipCard {
                            card: ir::ObjectRef::Source,
                            minimum_height: ir::PhysicalDistance::Feet(ir::Expr::Constant(1)),
                            surface: Some(ir::PhysicalSurface::Battlefield),
                        },
                },
        },
        ir::Instruction::If {
            condition:
                ir::Condition::PhysicalFlip {
                    result: ir::ResultId(test_result),
                    test: ir::PhysicalFlipTest::FullTurnsAtLeast(1),
                },
            then: on_success,
            otherwise: on_failure,
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() || !on_failure.instructions.is_empty() {
        return None;
    }
    let ir::Operation::Destroy {
        objects:
            ir::ObjectSet::Matching {
                objects,
                filter: ir::ObjectFilter::Not(excluded),
            },
        regeneration: true,
    } = single_operation(on_success)?
    else {
        return None;
    };
    let ir::ObjectSet::PhysicalContacts {
        result: ir::ResultId(contact_result),
        relation: ir::PhysicalContact::Touches,
    } = objects.as_ref()
    else {
        return None;
    };
    if flip_result != test_result || flip_result != contact_result {
        return None;
    }
    if !matches!(excluded.as_ref(), ir::ObjectFilter::Token) {
        return None;
    }
    let cost = ManaCostExpr {
        symbols: vec![ManaSymbol::Generic(1)],
    };
    Some(
        crate::compiler_optional_destruction::deterministic_flip_destruction(ordinary_activation(
            cost, true,
        )),
    )
}
