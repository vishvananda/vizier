//! Tokens that a later instruction reads, and power and toughness that the
//! creating instruction gives.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    CREATED_OBJECTS_CAPTURE, NativeRegistry, Operation, Program, ProposalKind, Register,
};

use super::frame::{NodeAbility, NodeBody};
use super::tests::audit;

fn spell(text: &str) -> NodeBody {
    let mut audits = audit("Sorcery", text);
    let Some(NodeAbility::Spell(body)) = audits[0].lowered.take() else {
        panic!("{text} did not lower: {audits:?}");
    };
    vizier_rules::verify(&body.program, &NativeRegistry::default()).expect("a verified program");
    body
}

fn creation_result(program: &Program) -> Option<Register> {
    program.operations.iter().find_map(|operation| {
        if let Operation::ProposeEventWithResult {
            out,
            kind: ProposalKind::CreateToken,
            ..
        } = operation
        {
            Some(*out)
        } else {
            None
        }
    })
}

fn refuses(text: &str) -> bool {
    !audit("Sorcery", text)[0].refusals.is_empty()
}

#[test]
fn a_later_effect_reads_the_result_of_the_creation() {
    for text in [
        "Create two 1/1 red Goblin creature tokens. Those tokens gain haste until end of turn.",
        "Create a 0/0 green and blue Fractal creature token. Put three +1/+1 counters on it.",
    ] {
        let body = spell(text);
        assert!(creation_result(&body.program).is_some(), "{text}");
    }
    // Nothing reads the tokens, so the proposal keeps no result.
    let body = spell("Create two 1/1 red Goblin creature tokens.");
    assert!(creation_result(&body.program).is_none());
}

#[test]
fn a_delayed_movement_captures_exactly_the_created_tokens() {
    let body = spell(
        "Create three 2/2 white Knight creature tokens. Exile them at the beginning of the next cleanup step.",
    );
    let created = creation_result(&body.program).expect("a creation result");
    assert!(body.program.operations.contains(&Operation::Capture {
        capture_tag: CREATED_OBJECTS_CAPTURE,
        value: created,
    }));
    assert!(body.scheduled.is_some());
    // The captured set is for the schedule, so instructions can follow it and
    // a mode can state it.
    for text in [
        "Create three 2/2 white Knight creature tokens. Exile them at the beginning of the next cleanup step. You gain 1 life.",
        "Choose one —\n• Create a 2/2 white Knight creature token. Sacrifice it at the beginning of the next end step.\n• You gain 3 life.",
    ] {
        assert!(!refuses(text), "{text}");
    }
    // One ability holds one scheduled part, and its modes share it.
    for text in [
        "Create a 2/2 white Knight creature token. Exile it at the beginning of the next end step. Create a 1/1 white Soldier creature token. Exile it at the beginning of the next end step.",
        "Choose one —\n• Create a 2/2 white Knight creature token. Sacrifice it at the beginning of the next end step.\n• Create a 1/1 white Soldier creature token. Exile it at the beginning of the next end step.",
    ] {
        assert!(refuses(text), "{text}");
    }
}

#[test]
fn a_given_size_is_the_sixth_input_of_the_creation() {
    let body = spell(
        "Create an X/X green Ooze creature token, where X is the number of creatures you control.",
    );
    assert_eq!(body.tokens[0].size_at_creation, [true, true]);
    assert!(body.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs } if inputs.len() == 6
    )));
    let printed = spell("Create a 3/3 green Ooze creature token.");
    assert_eq!(printed.tokens[0].size_at_creation, [false, false]);
}

#[test]
fn a_noncreature_token_needs_no_power_and_toughness() {
    let body = spell("Create a colorless artifact token named Scrap.");
    assert_eq!(
        body.tokens[0].permanent_types,
        [crate::PermanentType::Artifact]
    );
}

#[test]
fn two_numbers_of_one_expression_are_one_value() {
    use super::tokens::created::size;
    let x = ir::Expr::AnnouncedX;
    let one = ir::Expr::Constant(1);
    assert_eq!(size(&x, &x).map(|size| size.given), Some([true, true]));
    assert_eq!(size(&one, &x).map(|size| size.given), Some([false, true]));
    assert_eq!(size(&x, &one).map(|size| size.printed), Some([0, 1]));
    assert!(size(&x, &x).is_some_and(|size| size.toughness.is_none()));
    // Another toughness is a second value.
    let two = size(&x, &ir::Expr::EventAmount).unwrap();
    assert_eq!(two.given, [true, true]);
    assert!(matches!(two.toughness, Some(ir::Expr::EventAmount)));
}

#[test]
fn created_receipt_does_not_name_a_battlefield_move() {
    use super::bindings::{Resolution, Scope};
    use super::context::Lowering;
    use super::{objects::Objects, performed, tokens::created};
    use vizier_rules::ValueType;

    fn noted(operation: &ir::Operation, proposal: ProposalKind, types: &[ValueType]) -> Scope {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        let inputs = types
            .iter()
            .map(|kind| scope.emitter.parameter(*kind))
            .collect();
        let mark = scope.emitter.mark();
        scope.emitter.push(Operation::ProposeEvent {
            kind: proposal,
            inputs,
        });
        performed::note(&mut scope, 7, operation, mark);
        scope
    }

    let create: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind": "CreateTokens", "args": {
            "players": {"kind": "One", "args": {"kind": "AbilityController"}},
            "tokens": [],
            "entry": {"controller": null, "counters": [], "states": [], "tapped": false}
        }
    }))
    .unwrap();
    let movement: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind": "Move", "args": {
            "objects": {"kind": "Targets", "args": 0},
            "destination": {"Battlefield": {
                "arrival": {"controller": null, "counters": [], "states": [], "tapped": false},
                "controller": {"Player": {"kind": "AbilityController"}}
            }},
            "qualifiers": []
        }
    }))
    .unwrap();
    let objects = ir::ObjectSet::Created(ir::ResultId(7));
    let mut creation = noted(
        &create,
        ProposalKind::CreateToken,
        &[ValueType::Definition, ValueType::Player, ValueType::Int],
    );
    assert!(matches!(
        created::set(&mut Lowering::default(), &mut creation, &objects, 7),
        Ok(Objects::Set(_, _))
    ));
    let mut moved = noted(
        &movement,
        ProposalKind::ZoneMove,
        &[ValueType::Target, ValueType::Region, ValueType::Player],
    );
    assert!(performed::entered(&moved, 7, false));
    assert!(created::set(&mut Lowering::default(), &mut moved, &objects, 7).is_err());
}
