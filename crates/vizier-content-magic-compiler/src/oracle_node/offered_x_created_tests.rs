//! The printed optional X payment, token creation, and linked end-step delay.

use crate::oracle_node::{
    CompilePath,
    context::Lowering,
    frame::{self, NodeAbility},
};
use oracle_ir_grammar::model::ir;
use serde_json::Value;
use vizier_rules::{
    ActionKind, CREATED_OBJECTS_CAPTURE, GATHERED_AMOUNT_CAPTURE, ManaCostColor, ManaCostSymbol,
    Operation, ProposalKind, ScheduleBoundaryKind, ScheduleStep,
};

// The supplied typed reading; its v248 delta reports no change.
fn reading() -> Value {
    serde_json::from_str(include_str!("offered_x_created_reading.json")).unwrap()
}

fn lower(value: Value) -> Result<NodeAbility, crate::oracle_node::context::Refused> {
    let ability: ir::Ability = serde_json::from_value(value).unwrap();
    frame::lower_ability(&mut Lowering::default(), &ability)
}

#[test]
fn offered_x_created_attacking_tokens_schedule_only_when_paid() {
    let NodeAbility::Triggered(triggered) = lower(reading()).expect("typed ability lowers") else {
        panic!("expected a triggered ability");
    };
    let body = triggered.body;
    let payment = body
        .program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::PayCost { out, cost, .. } = operation {
                Some((*out, cost))
            } else {
                None
            }
        })
        .expect("ordinary payment instruction");
    assert!(!payment.1.mandatory && payment.1.any && !payment.1.repeated);
    assert_eq!(
        payment.1.symbols,
        [ManaCostSymbol::Colored(ManaCostColor::Red)]
    );
    assert!(payment.1.generic.is_none());
    let spent = body
        .program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::LoadCapture {
                out,
                capture_tag: GATHERED_AMOUNT_CAPTURE,
            } = operation
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("payment amount");
    let (paid, declined) = body
        .program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::If {
                condition,
                then_operations,
                else_operations,
            } = operation
                && *condition == payment.0
            {
                Some((then_operations, else_operations))
            } else {
                None
            }
        })
        .expect("payment outcome branch");
    assert!(declined.is_empty());
    let inputs = paid
        .iter()
        .find_map(|operation| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
            }
            | Operation::ProposeEventWithResult {
                kind: ProposalKind::CreateToken,
                inputs,
                ..
            } = operation
            {
                Some(inputs)
            } else {
                None
            }
        })
        .expect("creation in paid branch");
    assert_eq!(inputs.len(), 5);
    assert_eq!(inputs[2], spent);
    for flag in &inputs[3..] {
        assert!(paid.iter().any(|operation| matches!(operation,
            Operation::ConstBool { out, value: true } if out == flag)));
    }
    let capture = paid
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::Capture {
                    capture_tag: CREATED_OBJECTS_CAPTURE,
                    ..
                }
            )
        })
        .expect("created set capture");
    let create = paid
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    ..
                } | Operation::ProposeEventWithResult {
                    kind: ProposalKind::CreateToken,
                    ..
                }
            )
        })
        .expect("creation");
    let schedule = paid
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ScheduleProgram,
                    ..
                }
            )
        })
        .expect("schedule");
    assert!(create < capture && capture < schedule);
    let Operation::Capture { value, .. } = &paid[capture] else {
        panic!("created set capture");
    };
    assert!(
        paid[create..capture]
            .iter()
            .any(|operation| matches!(operation,
                Operation::ProposeEventWithResult { out, kind: ProposalKind::CreateToken, .. }
                    if out == value
            )),
        "capture must use the created objects"
    );
    assert!(paid.iter().any(|operation| matches!(operation,
        Operation::ConstScheduleBoundary { value, .. }
            if *value == ScheduleBoundaryKind::any(ScheduleStep::End))));
    assert!(paid.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    let child = body.scheduled.expect("linked scheduled ability");
    let NodeAbility::Triggered(child) = &child.ability else {
        panic!("expected scheduled trigger");
    };
    assert!(child.condition.is_none());
    assert_eq!(
        child.body.program,
        vizier_content_magic::captured_set_exile_unless_blessed_program()
    );
}

#[test]
fn offered_x_created_attacking_tokens_refuse_unbound_or_changed_operands() {
    let original = reading();
    for (path, replacement) in [
        (
            "/args/body/instructions/0/args/operation/args/optional",
            serde_json::json!(false),
        ),
        (
            "/args/body/instructions/0/args/operation/args/cost/parts/0/ManaWithX/mana",
            serde_json::json!(["X", "X", {"Color":"Red"}]),
        ),
        (
            "/args/body/instructions/1/args/condition/args",
            serde_json::json!(9),
        ),
        (
            "/args/body/instructions/1/args/then/instructions/0/args/operation/args/tokens/0/amount/args",
            serde_json::json!(9),
        ),
        (
            "/args/body/instructions/1/args/then/instructions/1/args/operation/args/body/instructions/0/args/then/instructions/0/args/operation/args/objects/args",
            serde_json::json!(9),
        ),
        (
            "/args/body/instructions/1/args/then/instructions/1/args/operation/args/event/Turn/point",
            serde_json::json!("CombatBegins"),
        ),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(path).expect("typed reading path") = replacement;
        assert!(lower(changed).is_err(), "{path}");
    }
}

#[test]
fn tilonallis_summoner_printed_composition_compiles_through_node() {
    let source: crate::CardSource = serde_json::from_str(r#"{
  "oracle_id": "830d3450-18e7-4bac-b330-3906ef5e4514",
  "name": "Tilonalli's Summoner",
  "layout": "normal",
  "mana_cost": "{1}{R}",
  "type_line": "Creature — Human Shaman",
  "oracle_text": "Ascend (If you control ten or more permanents, you get the city's blessing for the rest of the game.)\nWhenever this creature attacks, you may pay {X}{R}. If you do, create X 1/1 red Elemental creature tokens that are tapped and attacking. At the beginning of the next end step, exile those tokens unless you have the city's blessing.",
  "power": "1",
  "toughness": "1",
  "keywords": [
    "Ascend"
  ],
  "colors": [
    "R"
  ],
  "color_identity": [
    "R"
  ]
}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    assert!(card.is_ok());
}
