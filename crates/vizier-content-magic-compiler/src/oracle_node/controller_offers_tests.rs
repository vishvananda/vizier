//! Offers to the controller for each player of a loop.
use super::super::whole_visits_tests::{all, applies, loops, programs};
use super::offer;
use oracle_ir_grammar::model::ir;
use serde_json::json;
use vizier_rules::{
    ActionKind, CREATED_OBJECTS_CAPTURE, DecisionKind, Operation, ProposalKind, ValueType,
};

/// The controller answers once in each visit. One creation takes all accepted
/// players, and its one delayed trigger needs a created token.
#[test]
fn accepted_offers_are_one_creation_with_one_later_exile() {
    let abilities = programs(
        "Creature — Human",
        "Whenever a creature you control attacks a player, for each other opponent, you may \
         create a token that's a copy of that creature, tapped and attacking that opponent. \
         Exile those tokens at the beginning of the next end step.",
    )
    .unwrap();
    let [program, _exile] = abilities.as_slice() else {
        panic!("the offer and its delayed trigger: {abilities:?}");
    };
    let asks = |operations: &[Operation]| {
        all(operations)
            .into_iter()
            .filter(|operation| {
                matches!(
                    operation,
                    Operation::Choose {
                        kind: DecisionKind::Boolean,
                        ..
                    }
                )
            })
            .count()
    };
    let visits = loops(program);
    assert_eq!(
        visits.iter().map(|(_, visit)| asks(visit)).sum::<usize>(),
        1
    );
    assert_eq!(asks(&program.operations), 1);
    let creations: Vec<_> = all(&program.operations)
        .into_iter()
        .filter_map(|operation| {
            if let Operation::ProposeEventWithResult {
                kind: ProposalKind::CreateTokenCopy,
                out,
                inputs,
            } = operation
            {
                Some((*out, inputs))
            } else {
                None
            }
        })
        .collect();
    let [(made, inputs)] = creations.as_slice() else {
        panic!("one creation: {program:?}");
    };
    assert_eq!(
        inputs.last().map(|input| input.value_type),
        Some(ValueType::PlayerSet)
    );
    let Some(Operation::If {
        then_operations,
        else_operations,
        ..
    }) = program.operations.iter().rev().nth(1)
    else {
        panic!("a schedule that depends on a token: {program:?}");
    };
    assert!(else_operations.is_empty());
    assert_eq!(applies(then_operations, ActionKind::ScheduleProgram), 1);
    assert!(then_operations.contains(&Operation::Capture {
        capture_tag: CREATED_OBJECTS_CAPTURE,
        value: *made,
    }));
}

fn you() -> ir::PlayerRef {
    ir::PlayerRef::AbilityController
}

fn visited() -> ir::PlayerRef {
    ir::PlayerRef::Bound(ir::LoopBinding(0))
}

fn program(instruction: ir::Instruction) -> ir::Program {
    ir::Program {
        instructions: vec![instruction],
    }
}

fn effect(result: u32, operation: serde_json::Value) -> ir::Instruction {
    ir::Instruction::Effect {
        result: ir::ResultId(result),
        operation: serde_json::from_value(operation).unwrap(),
    }
}

/// An offer to `asked` to create a token, and what follows when they accept.
fn visit(asked: ir::PlayerRef, later: ir::Instruction) -> ir::Program {
    let creation = effect(
        0,
        json!({"kind":"CreateTokens","args":{
            "players":{"kind":"One","args":{"kind":"AbilityController"}},"tokens":[],
            "entry":{"controller":null,"counters":[],"states":[],"tapped":false}
        }}),
    );
    ir::Program {
        instructions: vec![
            ir::Instruction::Effect {
                result: ir::ResultId(1),
                operation: ir::Operation::PayCost {
                    player: asked.clone(),
                    cost: ir::Cost {
                        parts: vec![ir::CostPart::PlayerAction {
                            player: asked,
                            body: program(creation),
                        }],
                    },
                    optional: true,
                },
            },
            ir::Instruction::If {
                condition: ir::Condition::PaymentChosen(ir::ResultId(1)),
                then: program(later),
                otherwise: ir::Program {
                    instructions: Vec::new(),
                },
            },
        ],
    }
}

/// "If you do, draw a card" is one draw for each accepted offer, and a trigger
/// that names the visited player is one for each of them. Neither is one
/// instruction for all visits.
#[test]
fn only_one_trigger_for_all_tokens_follows_the_offers() {
    let delay = |players: serde_json::Value| {
        effect(
            3,
            json!({"kind":"CreateDelayedTrigger","args":{
                "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{
                    "kind":"Move","args":{"objects":{"kind":"Created","args":0},
                    "destination":{"Exile":{
                        "arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},
                    "qualifiers":[]}}}}]},
                "event":{"Turn":{"players":players,"point":"EndStepBegins"}},
                "expires":null,"intervening_if":null,"start":"Immediately"
            }}),
        )
    };
    let all = json!({"kind":"All"});
    let theirs = json!({"kind":"One","args":{"kind":"Bound","args":0}});
    let draw = effect(
        3,
        json!({"kind":"Draw","args":{
            "players":{"kind":"One","args":{"kind":"AbilityController"}},
            "amount":{"kind":"Constant","args":1}
        }}),
    );
    assert!(offer(&visit(you(), delay(all.clone())), 0).is_some());
    assert!(
        offer(&visit(visited(), delay(all)), 0).is_none(),
        "another decider"
    );
    assert!(
        offer(&visit(you(), delay(theirs)), 0).is_none(),
        "one trigger each"
    );
    assert!(offer(&visit(you(), draw), 0).is_none(), "one draw each");
}
