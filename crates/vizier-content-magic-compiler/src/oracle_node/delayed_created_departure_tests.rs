use super::{Resolution, Scope, register};
use crate::oracle_node::{bindings::Bindings, context::Lowering, frame::NodeAbility};
use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_rules::{Operation, ProgramKind, ProposalKind, Register, ValueType};

fn delay() -> Value {
    json!({"kind":"CreateDelayedTrigger","args":{
        "event":{"Object":{"event":"LeavesBattlefield",
            "objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
        "start":"Immediately","expires":null,"intervening_if":null,
        "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,
            "operation":{"kind":"Move","args":{"objects":{"kind":"Created","args":7},
                "destination":{"Exile":{"arrival":{"counters":[],"states":[]},
                    "visibility":"FaceUp"}},"qualifiers":[]}}
        }}]}
    }})
}

fn lower(value: Value) -> Option<Scope> {
    let operation: ir::Operation = serde_json::from_value(value).unwrap();
    let ir::Operation::CreateDelayedTrigger { body, .. } = &operation else {
        return None;
    };
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        bindings: Bindings::with_source(),
        final_step: true,
        ..Scope::default()
    };
    let inputs = [ValueType::Definition, ValueType::Player, ValueType::Int]
        .into_iter()
        .map(|ty| scope.emitter.parameter(ty))
        .collect::<Vec<_>>();
    scope.creations.insert(7, inputs.clone());
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::CreateToken,
        inputs,
    });
    register(&mut Lowering::default(), &mut scope, &operation, body)?.ok()?;
    Some(scope)
}

#[test]
fn source_departure_binds_one_creation_and_one_linked_trigger() {
    let mut scope = lower(delay()).expect("created set");
    let part = scope.scheduled.take().unwrap();
    let NodeAbility::Triggered(child) = &part.ability else {
        panic!("expected triggered payload")
    };
    assert_eq!(
        child.trigger.spec.event,
        crate::TriggerEventKind::ZoneChange
    );
    assert_eq!(
        child.trigger.spec.from_zone,
        Some(crate::AbilityZone::Battlefield)
    );
    assert_eq!(
        child.body.program,
        vizier_content_magic::captured_set_exile_program()
    );
    let mut program = scope.emitter.finish(ProgramKind::TriggerResolution);
    assert!(vizier_content_magic::created_departure::registers(&program));
    let Operation::Capture { value, .. } = &mut program.operations[2] else {
        panic!("receipt")
    };
    *value = Register::new(u16::MAX, ValueType::ObjectSet);
    assert!(!vizier_content_magic::created_departure::registers(
        &program
    ));
}

#[test]
fn source_departure_rejects_another_event_receipt_or_destination() {
    let mut other = delay();
    other["args"]["event"]["Object"]["objects"] = json!({"kind":"Token"});
    assert!(lower(other).is_none());
    let mut other = delay();
    other["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["objects"]["args"] =
        json!(8);
    assert!(lower(other).is_none());
    let mut other = delay();
    other["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["destination"]["Exile"]
        ["visibility"] = json!("FaceDown");
    assert!(lower(other).is_none());
}
