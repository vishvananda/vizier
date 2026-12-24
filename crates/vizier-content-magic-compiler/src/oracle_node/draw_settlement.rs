//! Typed facts for the deployed drawn-card settlement continuation.
use super::super::{
    bindings::{Extent, Resolution, Scope},
    context::{Lowered, Lowering, NodeCapability},
    operation,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS};

#[derive(Clone, Copy, Debug)]
pub(in super::super) enum Stage {
    Draw {
        result: u32,
        count: u16,
    },
    Choosing {
        draw: u16,
    },
    Chosen {
        draw: u16,
        count: u16,
        result: u32,
    },
    Loop {
        draw: u16,
        count: u16,
        binding: u32,
    },
    Paid {
        draw: u16,
        count: u16,
        binding: u32,
        result: u32,
        life: u32,
    },
    Moving {
        draw: u16,
        count: u16,
        binding: u32,
        life: u32,
    },
    Complete,
}

fn bounded(n: i64) -> Option<u16> {
    u16::try_from(n)
        .ok()
        .filter(|n| (1..=MAXIMUM_BOUNDED_ITEMS).contains(n))
}

/// Whether the branch that follows the payment settles the drawn cards: it
/// begins by choosing among them. Any other branch is an ordinary optional
/// draw, which the payment owners lower.
fn settles_drawn_cards(next: Option<&ir::Instruction>) -> bool {
    matches!(
        next,
        Some(ir::Instruction::If { then, .. })
            if matches!(
                then.instructions.first(),
                Some(ir::Instruction::Effect {
                    operation: ir::Operation::ChooseObjects { .. },
                    ..
                })
            )
    )
}

/// Whether the settlement can be the first step of a whole triggered
/// resolution.
fn may_start(scope: &Scope, result: u32, next: Option<&ir::Instruction>) -> bool {
    scope.resolution == Resolution::Triggered
        && scope.extent == Extent::Whole
        && scope.emitter.program_is_empty()
        && !scope.bindings.announces()
        && !scope.optional_resolution
        && result != u32::MAX
        && settles_drawn_cards(next)
}

/// Each invocation consumes only its own instruction. Recursive calls visit the
/// children of a control-flow node; the receipt and loop identity remain typed.
/// `next` is the instruction that follows, which only the first one reads.
pub(in super::super) fn instruction(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    next: Option<&ir::Instruction>,
) -> Option<Lowered<()>> {
    let stage = scope.draw_settlement;
    if stage.is_none() {
        let ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::PayCost {
                    player: ir::PlayerRef::AbilityController,
                    cost,
                    optional: true,
                },
        } = instruction
        else {
            return None;
        };
        let [
            ir::CostPart::Draw {
                count: ir::Expr::Constant(count),
            },
        ] = cost.parts.as_slice()
        else {
            return None;
        };
        if !may_start(scope, result.0, next) {
            return None;
        }
        let count = bounded(*count).filter(|count| *count == 2)?;
        scope.draw_settlement = Some(Stage::Draw {
            result: result.0,
            count,
        });
        return Some(Ok(()));
    }
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("drawn-card settlement operand"),
        )
    };
    let stage = stage.expect("checked stage");
    let answer = match (stage, instruction) {
        (
            Stage::Draw { result, count },
            ir::Instruction::If {
                condition: ir::Condition::PaymentChosen(id),
                then,
                otherwise,
            },
        ) if id.0 == result && otherwise.instructions.is_empty() && scope.final_step => {
            scope.draw_settlement = Some(Stage::Choosing { draw: count });
            let old = std::mem::replace(&mut scope.extent, Extent::Whole);
            let result = super::lower_sequence(lowering, scope, then);
            scope.extent = old;
            if result.is_err() || !matches!(scope.draw_settlement, Some(Stage::Complete)) {
                Err(invalid(lowering))
            } else {
                Ok(())
            }
        }
        (
            Stage::Choosing { draw },
            ir::Instruction::Effect {
                result,
                operation:
                    ir::Operation::ChooseObjects {
                        player: ir::PlayerRef::AbilityController,
                        objects,
                        count: ir::Count::AsManyAsCan(ir::Expr::Constant(count)),
                        constraints,
                    },
            },
        ) if constraints.is_empty()
            && result.0 != u32::MAX
            && matches!(
                super::super::objects::controller_hand_filter(objects),
                Some(ir::ObjectFilter::History {
                    event: ir::ObjectHistory::Drawn(None),
                    window: ir::ObjectWindow::ThisTurn
                })
            ) =>
        {
            if let Some(count) = bounded(*count) {
                scope.draw_settlement = Some(Stage::Chosen {
                    draw,
                    count,
                    result: result.0,
                });
                Ok(())
            } else {
                Err(invalid(lowering))
            }
        }
        (
            Stage::Chosen {
                draw,
                count,
                result,
            },
            ir::Instruction::ForEachObject {
                objects,
                binding,
                body,
            },
        ) if matches!(super::super::objects::controller_hand_filter(objects), Some(ir::ObjectFilter::InSet(set)) if matches!(set.as_ref(), ir::ObjectSet::Selected(id) if id.0 == result))
            && scope.final_step =>
        {
            scope.draw_settlement = Some(Stage::Loop {
                draw,
                count,
                binding: binding.0,
            });
            let old = std::mem::replace(&mut scope.extent, Extent::Whole);
            let result = super::lower_sequence(lowering, scope, body);
            scope.extent = old;
            if result.is_err() || !matches!(scope.draw_settlement, Some(Stage::Complete)) {
                Err(invalid(lowering))
            } else {
                Ok(())
            }
        }
        (
            Stage::Loop {
                draw,
                count,
                binding,
            },
            ir::Instruction::Effect {
                result,
                operation:
                    ir::Operation::PayCost {
                        player: ir::PlayerRef::AbilityController,
                        cost,
                        optional: true,
                    },
            },
        ) => {
            if let [ir::CostPart::Life(ir::Expr::Constant(life))] = cost.parts.as_slice()
                && let Ok(life) = u32::try_from(*life)
                && life > 0
                && result.0 != u32::MAX
            {
                scope.draw_settlement = Some(Stage::Paid {
                    draw,
                    count,
                    binding,
                    result: result.0,
                    life,
                });
                return Some(Ok(()));
            }
            Err(invalid(lowering))
        }
        (
            Stage::Paid {
                draw,
                count,
                binding,
                result,
                life,
            },
            ir::Instruction::If {
                condition: ir::Condition::Not(test),
                then,
                otherwise,
            },
        ) if matches!(test.as_ref(), ir::Condition::PaymentChosen(id) if id.0 == result)
            && otherwise.instructions.is_empty()
            && scope.final_step =>
        {
            scope.draw_settlement = Some(Stage::Moving {
                draw,
                count,
                binding,
                life,
            });
            let old = std::mem::replace(&mut scope.extent, Extent::Whole);
            let result = super::lower_sequence(lowering, scope, then);
            scope.extent = old;
            if result.is_err() || !matches!(scope.draw_settlement, Some(Stage::Complete)) {
                Err(invalid(lowering))
            } else {
                Ok(())
            }
        }
        (
            Stage::Moving {
                draw,
                count,
                binding,
                life,
            },
            ir::Instruction::Effect {
                operation:
                    ir::Operation::Move {
                        objects: ir::ObjectSet::One(ir::ObjectRef::Bound(id)),
                        destination:
                            ir::MovementDestination::Library {
                                position: ir::LibraryPosition::Top,
                                order: ir::MovementOrder::DestinationDefault,
                                arrival,
                            },
                        qualifiers,
                    },
                ..
            },
        ) if id.0 == binding
            && qualifiers.is_empty()
            && arrival.counters.is_empty()
            && arrival.states.is_empty()
            && scope.final_step =>
        {
            let player = scope.controller();
            let draw = scope.emitter.constant(i64::from(draw));
            let count = scope.emitter.constant(i64::from(count));
            let life = scope.emitter.constant(i64::from(life));
            operation::apply(
                scope,
                ActionKind::ThisTurnDrawnCardsLifeSettlement,
                vec![player, draw, count, life],
                MAXIMUM_BOUNDED_ITEMS,
            );
            scope.optional_resolution = true;
            scope.draw_settlement = Some(Stage::Complete);
            Ok(())
        }
        _ => Err(invalid(lowering)),
    };
    Some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use vizier_rules::Operation;

    #[test]
    fn drawn_cards_settlement_normal_program_and_catalog() {
        let source = crate::oracle_node::tests::probe_source(
            "Enchantment",
            "At the beginning of your draw step, you may draw two additional cards. If you do, choose two cards in your hand drawn this turn. For each of those cards, pay 4 life or put the card on top of your library.",
        );
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.trigger_optional);
        let program = &ability.program;
        assert!(matches!(program.operations.as_slice(), [
            Operation::ConstInt { out: draw, value: 2 },
            Operation::ConstInt { out: choose, value: 2 },
            Operation::ConstInt { out: life, value: 4 },
            Operation::ApplyAction { kind: ActionKind::ThisTurnDrawnCardsLifeSettlement, inputs, continuation_slot: Some(0), item_bound: MAXIMUM_BOUNDED_ITEMS },
            Operation::Return,
        ] if inputs.as_slice() == [program.parameters[0], *draw, *choose, *life]));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    /// A branch that does not choose drawn cards is an ordinary optional draw.
    #[test]
    fn optional_draw_with_another_branch_is_not_a_settlement() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for text in [
            "Whenever a creature you control deals combat damage to a player, you may draw two cards. If you do, discard a card.",
            "Whenever a creature you control deals combat damage to a player, you may draw two cards. If you do, you lose 2 life.",
        ] {
            let source = crate::oracle_node::tests::probe_source("Enchantment", text);
            let (path, card) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{:?}",
                compiler.audit_nodes(&source)
            );
            let card = card.unwrap();
            assert!(
                !card.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|operation| matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::ThisTurnDrawnCardsLifeSettlement,
                            ..
                        }
                    ))
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }

    #[test]
    fn drawn_cards_settlement_rejects_wrong_payment_and_loop_binding() {
        let mut receipt_scope = Scope {
            resolution: Resolution::Triggered,
            draw_settlement: Some(Stage::Draw {
                result: 7,
                count: 2,
            }),
            final_step: true,
            ..Scope::default()
        };
        let wrong_receipt: ir::Instruction = serde_json::from_value(serde_json::json!({
            "kind":"If", "args":{"condition":{"kind":"PaymentChosen","args":8},
            "then":{"instructions":[]},"otherwise":{"instructions":[]}}
        }))
        .unwrap();
        assert!(
            instruction(
                &mut Lowering::default(),
                &mut receipt_scope,
                &wrong_receipt,
                None
            )
            .unwrap()
            .is_err()
        );
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            draw_settlement: Some(Stage::Loop {
                draw: 2,
                count: 2,
                binding: 3,
            }),
            ..Scope::default()
        };
        let wrong_payer: ir::Instruction = serde_json::from_value(serde_json::json!({"kind":"Effect","args":{"result":2,"operation":{"kind":"PayCost","args":{"player":{"kind":"Active"},"optional":true,"cost":{"parts":[{"Life":{"kind":"Constant","args":4}}]}}}}})).unwrap();
        assert!(
            instruction(&mut Lowering::default(), &mut scope, &wrong_payer, None)
                .unwrap()
                .is_err()
        );
        scope.draw_settlement = Some(Stage::Moving {
            draw: 2,
            count: 2,
            binding: 3,
            life: 4,
        });
        scope.final_step = true;
        let wrong_object: ir::Instruction = serde_json::from_value(serde_json::json!({"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"Move","args":{"objects":{"kind":"One","args":{"kind":"Bound","args":4}},"destination":{"Library":{"position":"Top","order":"DestinationDefault","arrival":{"counters":[],"states":[]}}},"qualifiers":[]}}}})).unwrap();
        assert!(
            instruction(&mut Lowering::default(), &mut scope, &wrong_object, None)
                .unwrap()
                .is_err()
        );
    }
}
