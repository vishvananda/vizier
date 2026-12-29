use super::{body_payload, register};
use crate::oracle_node::{
    bindings::{Resolution, Scope},
    context::Lowering,
    frame::NodeAbility,
    performed,
};
use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_rules::{
    ActionKind, CREATED_OBJECTS_CAPTURE, Operation, ProgramKind, ProposalKind,
    ScheduleBoundaryKind, ScheduleStep, ValueType,
};

fn body(ring: bool) -> Value {
    let condition = if ring {
        json!({"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"SameObject","args":{"kind":"RingBearer","args":{"kind":"AbilityController"}}}}})
    } else {
        json!({"kind":"PlayerState","args":{"player":{"kind":"AbilityController"},"state":"CitysBlessing"}})
    };
    json!({"instructions":[{"kind":"If","args":{
        "condition":{"kind":"Not","args":condition},
        "otherwise":{"instructions":[]},
        "then":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{
            "kind":"Move","args":{"objects":{"kind":"Created","args":7},
            "destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},"qualifiers":[]}
        }}}]}
    }}]})
}

fn parsed(value: Value) -> ir::Program {
    serde_json::from_value(value).unwrap()
}

fn delay(body: &Value, point: &str) -> ir::Operation {
    serde_json::from_value(json!({"kind":"CreateDelayedTrigger","args":{
        "body":body,"event":{"Turn":{"players":{"kind":"All"},"point":point}},
        "expires":null,"intervening_if":null,"start":"Immediately"
    }}))
    .unwrap()
}

fn scope_with_creation() -> Scope {
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    let creation: ir::Operation = serde_json::from_value(json!({"kind":"CreateTokens","args":{
        "players":{"kind":"One","args":{"kind":"AbilityController"}},"tokens":[],
        "entry":{"controller":null,"counters":[],"states":[],"tapped":false}
    }}))
    .unwrap();
    let inputs = [ValueType::Definition, ValueType::Player, ValueType::Int]
        .into_iter()
        .map(|kind| scope.emitter.parameter(kind))
        .collect();
    let mark = scope.emitter.mark();
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::CreateToken,
        inputs,
    });
    performed::note(&mut scope, 7, &creation, mark);
    scope
}

#[test]
fn conditional_created_set_selects_canonical_resolution_and_schedules_capture() {
    for ring in [false, true] {
        let value = body(ring);
        let body = parsed(value.clone());
        let expected = if ring {
            vizier_content_magic::captured_set_exile_unless_source_ring_bearer_program()
        } else {
            vizier_content_magic::captured_set_exile_unless_blessed_program()
        };
        assert_eq!(body_payload(&body).unwrap().1, expected);
        let mut scope = scope_with_creation();
        assert!(
            register(
                &mut Lowering::default(),
                &mut scope,
                &delay(&value, "EndStepBegins"),
                &body
            )
            .unwrap()
            .is_ok()
        );
        // A frame cannot schedule a second linked payload.
        assert!(
            register(
                &mut Lowering::default(),
                &mut scope,
                &delay(&value, "EndStepBegins"),
                &body
            )
            .unwrap()
            .is_err()
        );
        let part = scope.scheduled.take().unwrap();
        let NodeAbility::Triggered(child) = &part.ability else {
            panic!("scheduled trigger")
        };
        assert_eq!(child.body.program, expected);
        assert!(child.condition.is_none());
        let program = scope.emitter.finish(ProgramKind::TriggerResolution);
        assert!(
            program
                .captures
                .iter()
                .any(|capture| capture.tag == CREATED_OBJECTS_CAPTURE
                    && capture.value_type == ValueType::ObjectSet)
        );
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::Capture {
                capture_tag: CREATED_OBJECTS_CAPTURE,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::End))));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                ..
            }
        )));
    }
}

#[test]
fn conditional_created_set_rejects_near_misses() {
    for ring in [false, true] {
        let original = body(ring);
        let mut cases = Vec::new();
        let mut v = original.clone();
        v["instructions"][0]["args"]["otherwise"]["instructions"] =
            v["instructions"][0]["args"]["then"]["instructions"].clone();
        cases.push(v);
        let mut v = original.clone();
        let extra = v["instructions"][0]["args"]["then"]["instructions"][0].clone();
        v["instructions"][0]["args"]["then"]["instructions"]
            .as_array_mut()
            .unwrap()
            .push(extra);
        cases.push(v);
        let mut v = original.clone();
        v["instructions"][0]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]["objects"] =
            json!({"kind":"Affected","args":7});
        cases.push(v);
        let mut v = original.clone();
        v["instructions"][0]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]["destination"]
            ["Exile"]["visibility"] = json!("FaceDown");
        cases.push(v);
        let mut v = original.clone();
        v["instructions"][0]["args"]["condition"] =
            v["instructions"][0]["args"]["condition"]["args"].clone();
        cases.push(v);
        let mut v = original.clone();
        if ring {
            v["instructions"][0]["args"]["condition"]["args"]["args"]["object"] =
                json!({"kind":"Candidate"});
        } else {
            v["instructions"][0]["args"]["condition"]["args"]["args"]["player"] =
                json!({"kind":"EventSubject"});
        }
        cases.push(v);
        let mut v = original.clone();
        if ring {
            v["instructions"][0]["args"]["condition"]["args"]["args"]["filter"]["args"]["args"] =
                json!({"kind":"EventSubject"});
        } else {
            v["instructions"][0]["args"]["condition"]["args"]["args"]["state"] = json!("Monarch");
        }
        cases.push(v);
        for value in cases {
            assert!(body_payload(&parsed(value)).is_none());
        }
        let body = parsed(original.clone());
        // No receipt in this scope, or a receipt belonging to a different instruction.
        assert!(
            register(
                &mut Lowering::default(),
                &mut Scope::default(),
                &delay(&original, "EndStepBegins"),
                &body
            )
            .is_none()
        );
        let mut wrong_receipt = original.clone();
        wrong_receipt["instructions"][0]["args"]["then"]["instructions"][0]["args"]["operation"]
            ["args"]["objects"]["args"] = json!(8);
        assert!(
            register(
                &mut Lowering::default(),
                &mut scope_with_creation(),
                &delay(&wrong_receipt, "EndStepBegins"),
                &parsed(wrong_receipt.clone())
            )
            .is_none()
        );
        // A phase for which the scheduler has no boundary is refused.
        assert!(
            register(
                &mut Lowering::default(),
                &mut scope_with_creation(),
                &delay(&original, "CombatBegins"),
                &body
            )
            .unwrap()
            .is_err()
        );
        let mut wrong_frame = scope_with_creation();
        wrong_frame.resolution = Resolution::Other;
        assert!(
            register(
                &mut Lowering::default(),
                &mut wrong_frame,
                &delay(&original, "EndStepBegins"),
                &body
            )
            .unwrap()
            .is_err()
        );
    }
}
