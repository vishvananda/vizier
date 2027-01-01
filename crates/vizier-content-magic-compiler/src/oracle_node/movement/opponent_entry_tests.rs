//! CR 400.7 and 608.2d. Bind the opponent once after an exile receipt.
use super::*;
use crate::oracle_node::{bindings::Bindings, body};
use serde_json::json;
use vizier_rules::{DecisionKind, Program, ProgramKind, SelectorKind, choice_prefix};

fn instructions() -> serde_json::Value {
    json!({"instructions": [
        {"kind":"Effect","args":{"result":20,"operation":{"kind":"LoseLife","args":{
            "players":{"kind":"One","args":{"kind":"AbilityController"}},
            "amount":{"kind":"Constant","args":2}
        }}}},
        {"kind":"Effect","args":{"result":21,"operation":{"kind":"Move","args":{
            "objects":{"kind":"One","args":{"kind":"Source"}},
            "destination":{"Exile":{"arrival":{"states":[],"counters":[]},"visibility":"FaceUp"}},
            "qualifiers":[]
        }}}},
        {"kind":"Effect","args":{"result":22,"operation":{"kind":"Move","args":{
            "objects":{"kind":"InZone","args":{
                "zone":"Exile","objects":{"kind":"Transition","args":{"phase":"After","result":21}}
            }},
            "destination":{"Battlefield":{
                "controller":{"Player":{"kind":"OneOf","args":{
                    "kind":"OpponentsOf","args":{"kind":"AbilityController"}
                }}},
                "arrival":{"states":[],"counters":[],"controller":null,"tapped":false}
            }},
            "qualifiers":[]
        }}}}
    ]})
}

fn lower(input: serde_json::Value, triggered: bool) -> Option<Program> {
    let mut scope = Scope {
        triggered_mode: triggered,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let program = serde_json::from_value(input).unwrap();
    body::lower_program(&mut Lowering::default(), &mut scope, &program).ok()?;
    Some(scope.emitter.finish(ProgramKind::TriggerResolution))
}

#[test]
fn opponent_answer_is_guarded_and_shared_by_the_entry_batch() {
    for prefix in [false, true] {
        let mut body = instructions();
        if !prefix {
            body["instructions"].as_array_mut().unwrap().remove(0);
        }
        let program = lower(body, true).expect("triggered mode");
        crate::default_ruleset().unwrap().verify(&program).unwrap();
        assert!(choice_prefix::staged_sequence(&program));
        let [
            prior @ ..,
            Operation::If {
                then_operations,
                else_operations,
                ..
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("expected a conditional entry")
        };
        assert!(else_operations.is_empty());
        assert!(prior.iter().any(|op| matches!(
            op,
            Operation::ProposeEventWithResult {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )));
        assert!(!prior.iter().any(|op| matches!(
            op,
            Operation::Choose { .. } | Operation::ValidateTarget { .. }
        )));
        let [
            Operation::Select {
                selector: SelectorKind::OpponentChoiceOptions,
                out,
                ..
            },
            Operation::Choose {
                options,
                out: answer,
                kind: DecisionKind::Player,
                maximum: 1,
                ..
            },
            Operation::ResolveRegion { .. },
            Operation::Simultaneous { operations, .. },
        ] = then_operations.as_slice()
        else {
            panic!("expected one opponent followed by a batch")
        };
        assert_eq!(options, out);
        let [Operation::ForEach { operations, .. }] = operations.as_slice() else {
            panic!("expected a move for each arrival")
        };
        assert!(matches!(operations.last(), Some(Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove, inputs
        }) if inputs.get(2) == Some(answer)));
    }
}

#[test]
fn opponent_entry_needs_the_typed_domain_and_a_matching_receipt() {
    assert!(lower(instructions(), false).is_none());
    let mut stale = instructions();
    stale["instructions"][2]["args"]["operation"]["args"]["objects"]["args"]["objects"]["args"]["result"] =
        json!(19);
    assert!(lower(stale, true).is_none());
    let mut wrong = instructions();
    wrong["instructions"][2]["args"]["operation"]["args"]["destination"]["Battlefield"]["controller"]
        ["Player"]["args"] = json!({"kind":"All"});
    assert!(lower(wrong, true).is_none());
}
