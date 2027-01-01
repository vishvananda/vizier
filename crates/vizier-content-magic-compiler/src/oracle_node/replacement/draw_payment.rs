//! A mandatory move in place of a draw and the consequence of being
//! unable to pay (CR 118.3, 121.2, 614.11). The event already cancelled
//! the draw. A second cancellation in the failure arm concerns that same
//! event, never the next draw.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, Operation, ProgramKind, ProposalKind, QueryKind,
    ValueType,
};

use super::{Lowered, Lowering};
use crate::oracle_node::{
    NodeBody, bindings::Scope, card_choice, choose, choose_domain, movement, objects, operation,
    players, values,
};

pub(super) struct Payment<'a> {
    domain: card_choice::Domain<'a>,
    destination: vizier_rules::RegionKind,
}

/// The receipt tested by the failure arm must be the mandatory cost of
/// this event. Neither an optional payment nor another player's cost
/// establishes whether the drawing player could return a card.
pub(super) fn payment(rest: &[ir::Instruction]) -> Option<Payment<'_>> {
    use ir::{Condition, Instruction, Operation as Op, PlayerRef};
    let [
        Instruction::Effect {
            result,
            operation:
                Op::PayCost {
                    player: PlayerRef::AbilityController,
                    optional: false,
                    cost,
                },
        },
        Instruction::If {
            condition: Condition::Not(test),
            then,
            otherwise,
        },
    ] = rest
    else {
        return None;
    };
    if result.0 == u32::MAX
        || !matches!(test.as_ref(), Condition::PaymentChosen(id) if id.0 == result.0)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let failure = super::draw_rule::instructions(then);
    if failure.cancels != 1
        || !matches!(failure.others.as_slice(), [Instruction::Effect {
            operation: Op::Keyword { actor, action: ir::KeywordAction::LoseGame },
            ..
        }] if players::is_controller(actor))
    {
        return None;
    }
    let [part] = cost.parts.as_slice() else {
        return None;
    };
    let (pool, destination) = movement_cost(part)?;
    let (owners, ir::EventZone::Graveyard, filter) = objects::player_cards(pool)? else {
        return None;
    };
    if !players::is_controller(owners) {
        return None;
    }
    let destination = if let ir::MovementDestination::OwnersHand(arrival) = destination
        && arrival.states.is_empty()
        && arrival.counters.is_empty()
        && matches!(filter, ir::ObjectFilter::Any)
    {
        vizier_rules::RegionKind::Hand
    } else if super::super::selected_move::enters_under_controller(destination)
        && matches!(filter, ir::ObjectFilter::CardType(CardType::Creature))
    {
        vizier_rules::RegionKind::Battlefield
    } else {
        return None;
    };
    Some(Payment {
        domain: card_choice::domain(pool)?,
        destination,
    })
}

/// A direct movement cost or a player action moving the exact selection.
fn movement_cost(part: &ir::CostPart) -> Option<(&ir::ObjectSet, &ir::MovementDestination)> {
    use ir::{CostPart, Count, Expr, Instruction, ObjectSet, Operation as Op, PlayerRef};
    if let CostPart::Move {
        selections,
        destination,
    } = part
    {
        let [selection] = selections.as_slice() else {
            return None;
        };
        return matches!(selection.choose, Some(Count::Exactly(Expr::Constant(1))))
            .then_some((&selection.objects, destination));
    }
    let CostPart::PlayerAction {
        player: PlayerRef::AbilityController,
        body,
    } = part
    else {
        return None;
    };
    let [
        Instruction::Effect {
            result: choice,
            operation:
                Op::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    objects,
                    count: Count::AsManyAsCan(Expr::Constant(1)),
                    constraints,
                },
        },
        Instruction::Effect {
            result: moved,
            operation:
                Op::Move {
                    objects: ObjectSet::Selected(selected),
                    destination,
                    qualifiers,
                },
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (choice.0 != u32::MAX
        && choice.0 != moved.0
        && selected.0 == choice.0
        && constraints.is_empty()
        && qualifiers.is_empty())
    .then_some((objects, destination))
}

impl Payment<'_> {
    pub(super) fn lower(self, lowering: &mut Lowering) -> Lowered<NodeBody> {
        let mut scope = Scope::default();
        let player = scope.controller();
        let later = scope.emitter.parameter(ValueType::Int);
        let pool = card_choice::candidates(lowering, &mut scope, self.domain)?;
        let hand = self.destination == vizier_rules::RegionKind::Hand;
        let candidates = if hand {
            pool
        } else {
            choose_domain::can_enter(&mut scope, pool)
        };
        let selected = choose::select(&mut scope, player, candidates, 1, true);
        // A required choice takes one if possible. The ordinary selection
        // cursor supplies an empty answer without a prompt if none qualify.
        scope.emitter.require(Capability::StateQuery);
        let count = values::query_int(&mut scope, QueryKind::ObjectSetSize, selected);
        let zero = scope.emitter.constant(0);
        let failed = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out: failed,
            comparison: IntegerComparison::Equal,
            left: count,
            right: zero,
        });
        scope.emitter.open_block();
        operation::apply(&mut scope, ActionKind::LoseGame, vec![player], 1);
        let then_operations = scope.emitter.close_block();
        scope.emitter.push(Operation::If {
            condition: failed,
            then_operations,
            else_operations: Vec::new(),
        });
        let region = movement::resolve_region(&mut scope, self.destination, hand.then_some(player));
        objects::each_optional(lowering, &mut scope, selected, |_, scope, target| {
            operation::propose(
                scope,
                ProposalKind::ZoneMove,
                Capability::ZoneMoveProposal,
                &[target, region, player],
            );
            Ok(())
        })?;
        // A later draw is a fresh event. Its rule and its domain must be
        // computed after this card moved, even when a loss was prevented.
        operation::propose(
            &mut scope,
            ProposalKind::Draw,
            Capability::DrawProposal,
            &[player, later],
        );
        Ok(NodeBody {
            event_amount_read: true,
            ..NodeBody::from_program(scope.emitter.finish(ProgramKind::TriggerResolution))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::{CompilePath, tests::probe_source};

    #[test]
    fn compulsory_draw_returns_compile_as_one_selection_and_a_deferred_draw() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (text, destination) in [
            (
                "At the beginning of your upkeep, put two eon counters on this enchantment, then mill cards equal to the number of eon counters on it.\nIf you would draw a card while your library has no cards in it, instead return a creature card from your graveyard to the battlefield. If you can't, you lose the game.",
                vizier_rules::RegionKind::Battlefield,
            ),
            (
                "If you would draw a card, return a card from your graveyard to your hand instead. If you can't, you lose the game.\nIf a card would be put into your graveyard from anywhere, exile that card instead.",
                vizier_rules::RegionKind::Hand,
            ),
        ] {
            let source = probe_source("Enchantment", text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{result:?}");
            let card = result.unwrap();
            let program = card
                .abilities
                .iter()
                .find_map(|ability| ability.event_body.as_ref())
                .unwrap();
            let [controller, later] = program.parameters.as_slice() else {
                panic!("expected drawing player and later draws")
            };
            assert_eq!(controller.value_type, ValueType::Player);
            assert_eq!(later.value_type, ValueType::Int);
            assert_eq!(program.operations.iter().filter(|op| matches!(
                op, Operation::ApplyAction {kind: ActionKind::ObjectSelection, inputs, ..} if inputs.len() == 3
            )).count(),1);
            assert!(program.operations.iter().any(|op| matches!(
                op, Operation::ResolveRegion {kind,..} if *kind == destination
            )));
            assert!(
                program
                    .required_capabilities
                    .contains(&Capability::CoreAction(ActionKind::LoseGame))
            );
            assert!(
                program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::ProposeEvent {
                kind: ProposalKind::Draw, inputs
            } if inputs.as_slice() == [*controller, *later]))
            );
        }
    }

    #[test]
    fn optional_or_unrelated_receipts_cannot_become_required_returns() {
        let payer = ir::PlayerRef::AbilityController;
        let actor = ir::PlayerSet::One(payer.clone());
        let cost = serde_json::from_value(serde_json::json!({
            "parts":[{"Move":{
                "selections":[{
                    "choose":{"Exactly":{"args":1,"kind":"Constant"}},
                    "objects":{"kind":"Zone","args":{
                        "kind":"Card","filter":{"kind":"Any"},
                        "scope":{"Players":{"zone":"Graveyard","players":actor}}
                    }}
                }],
                "destination":{"OwnersHand":{"counters":[],"states":[]}}
            }}]
        }))
        .unwrap();
        let mut rest = [
            ir::Instruction::Effect {
                result: ir::ResultId(1),
                operation: ir::Operation::PayCost {
                    player: payer,
                    optional: false,
                    cost,
                },
            },
            ir::Instruction::If {
                condition: ir::Condition::Not(Box::new(ir::Condition::PaymentChosen(
                    ir::ResultId(1),
                ))),
                then: ir::Program {
                    instructions: vec![
                        ir::Instruction::Effect {
                            result: ir::ResultId(2),
                            operation: ir::Operation::ModifyEvent {
                                change: ir::EventChange::Cancel,
                            },
                        },
                        ir::Instruction::Effect {
                            result: ir::ResultId(3),
                            operation: ir::Operation::Keyword {
                                actor,
                                action: ir::KeywordAction::LoseGame,
                            },
                        },
                    ],
                },
                otherwise: ir::Program {
                    instructions: Vec::new(),
                },
            },
        ];
        assert!(payment(&rest).is_some());
        let ir::Instruction::Effect {
            operation: ir::Operation::PayCost { optional, .. },
            ..
        } = &mut rest[0]
        else {
            unreachable!()
        };
        *optional = true;
        assert!(payment(&rest).is_none());
        let ir::Instruction::Effect {
            result,
            operation: ir::Operation::PayCost { optional, .. },
        } = &mut rest[0]
        else {
            unreachable!()
        };
        *optional = false;
        *result = ir::ResultId(0);
        assert!(payment(&rest).is_none());
    }
}
