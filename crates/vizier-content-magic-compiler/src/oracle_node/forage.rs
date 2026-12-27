//! Forage as a choice between two costs (rule 701.61a).
//!
//! To forage is to exile three cards from the payer's graveyard or to
//! sacrifice a Food. The instruction is rewritten to a payment of one of the
//! two, so the payment owner asks which one and tests that it can be paid.
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::SubType;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use crate::gather::Gather as _;

/// The receipt of a rewritten "may forage". The grammar numbers the results
/// that nothing reads from `u32::MAX` down, and no face has 61 of them.
const RECEIPT: u32 = u32::MAX - 61;

fn controller() -> ir::PlayerSet {
    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
}

fn choice() -> ir::Cost {
    ir::Cost {
        parts: vec![ir::CostPart::Choice(
            ways()
                .into_iter()
                .map(|way| ir::Cost { parts: vec![way] })
                .gather(),
        )],
    }
}

/// An activation cost with a forage, as one full cost for each way.
pub(super) fn activation_costs(cost: &ir::Cost) -> Option<Vec<ir::Cost>> {
    let at = cost.parts.iter().position(|part| {
        matches!(
            part,
            ir::CostPart::Keyword {
                action: ir::CostKeyword::Forage,
                amount: None,
            }
        )
    })?;
    let with = |way| {
        let mut cost = cost.clone();
        cost.parts[at] = way;
        cost
    };
    Some(ways().into_iter().map(with).gather())
}

/// The two ways to forage.
fn ways() -> [ir::CostPart; 2] {
    let food = ir::CostPart::Sacrifice {
        objects: ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::Subtype(SubType::Food),
        },
        choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
    };
    let cards = ir::CostPart::Move {
        selections: vec![ir::CostObjectSelection {
            objects: ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Graveyard,
                    players: controller(),
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            },
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(3))),
        }],
        destination: ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival: ir::ExileArrival::default(),
        },
    };
    [food, cards]
}

/// The controller's own forage, as an instruction.
fn is_forage(instruction: &ir::Instruction) -> bool {
    matches!(
        instruction,
        ir::Instruction::Effect {
            operation: ir::Operation::Keyword {
                action: ir::KeywordAction::Forage,
                actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            ..
        }
    )
}

/// The payment of the controller's forage that a printed payment states.
fn offered(instruction: &ir::Instruction) -> Option<ir::Instruction> {
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player: player @ ir::PlayerRef::AbilityController,
                cost,
                optional,
            },
    } = instruction
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [forage] = body.instructions.as_slice() else {
        return None;
    };
    is_forage(forage).then(|| payment(result.0, player.clone(), *optional))
}

fn payment(receipt: u32, player: ir::PlayerRef, optional: bool) -> ir::Instruction {
    ir::Instruction::Effect {
        result: ir::ResultId(receipt),
        operation: ir::Operation::PayCost {
            player,
            cost: choice(),
            optional,
        },
    }
}

/// "When you do" after the forage, as the test of the payment.
fn after_payment(next: &ir::Instruction) -> Option<ir::Instruction> {
    let mut next = next.clone();
    let ir::Instruction::Effect {
        operation: ir::Operation::ReflexiveTrigger { performed, .. },
        ..
    } = &mut next
    else {
        return None;
    };
    *performed = Some(ir::ResultId(RECEIPT));
    Some(next)
}

/// `instructions` with the forage at `index` stated as a payment. "You may
/// forage. When/if you do, ..." offers the payment itself.
pub(super) fn rewrite(
    instructions: &[ir::Instruction],
    index: usize,
) -> Option<Vec<ir::Instruction>> {
    let instruction = instructions.get(index)?;
    let replaced = if let Some(paid) = offered(instruction) {
        vec![paid]
    } else {
        let ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        } = instruction
        else {
            return None;
        };
        let (first, rest) = body.instructions.split_first()?;
        if !is_forage(first) || rest.is_empty() {
            return None;
        }
        let mut replaced = vec![payment(RECEIPT, ir::PlayerRef::AbilityController, true)];
        if let [next] = rest
            && let Some(reflexive) = after_payment(next)
        {
            replaced.push(reflexive);
        } else {
            replaced.push(ir::Instruction::If {
                condition: ir::Condition::PaymentChosen(ir::ResultId(RECEIPT)),
                then: ir::Program {
                    instructions: rest.to_vec(),
                },
                otherwise: ir::Program {
                    instructions: Vec::new(),
                },
            });
        }
        replaced
    };
    let mut rewritten = instructions[..index].to_vec();
    rewritten.extend(replaced);
    rewritten.extend_from_slice(&instructions[index + 1..]);
    Some(rewritten)
}

/// Lower what follows one of several alternative payments. The alternatives
/// share what they create.
pub(super) fn one_creation(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cost: &ir::Cost,
    lower: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<()>,
) -> Lowered<()> {
    let before = scope.scheduled.take();
    lower(lowering, scope)?;
    match (before, &scope.scheduled) {
        (Some(first), Some(second)) if first != *second => Err(lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Engine("second created ability"),
        )),
        (before, None) => {
            scope.scheduled = before;
            Ok(())
        }
        (None | Some(_), Some(_)) => Ok(()),
    }
}
