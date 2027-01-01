//! The event subject supplies a number. Its graveyard successor supplies
//! the object to move, even when both appear in one delayed instruction.

use super::{ActionKind, Lowering, Operation, ValueType, ir};
use crate::oracle_node::frame::{NodeAbility, lower_ability};
use serde_json::json;
use vizier_rules::{CaptureKind, CounterKind, QueryKind};

fn departure() -> ir::Ability {
    let counter = json!({"Named": "ChargeCounter"});
    let amount = json!({"kind":"Subtract","args":[
        {"kind":"CountCounters","args":{
            "kind":counter, "information":"CurrentOrLastKnown",
            "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"EventSubject"}}}
        }},
        {"kind":"Constant","args":2}
    ]});
    let movement = json!({"kind":"Move","args":{
        "objects":{"kind":"One","args":{"kind":"Query","args":{
            "index":0,"objects":{"kind":"InZone","args":{
                "zone":"Graveyard","objects":{"kind":"One","args":{"kind":"EventDestination"}}
            }}
        }}},
        "destination":{"Battlefield":{
            "controller":{"Player":{"kind":"AbilityController"}},
            "arrival":{"controller":null,"states":[],"tapped":false,"counters":[[counter,amount]]}
        }},
        "qualifiers":[]
    }});
    let delay = json!({"kind":"CreateDelayedTrigger","args":{
        "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},
        "start":"Immediately","expires":null,"intervening_if":null,
        "body":{"instructions":[{"kind":"Effect","args":{"result":1,"operation":movement}}]}
    }});
    serde_json::from_value(json!({"kind":"Triggered","args":{
        "event":{"ZoneChange":{
            "from":"Battlefield","to":"Graveyard",
            "objects":{"kind":"SameObject","args":{"kind":"Source"}}
        }},
        "limits":{"per_turn":null,"total":null},"resolution_exception":null,
        "announcement":{"modes":null,"targets":[]},
        "intervening_if":{"kind":"ObjectMatches","args":{
            "object":{"kind":"Source"},
            "filter":{"kind":"Counters","args":{
                "comparison":"Greater","kind":counter,"value":{"kind":"Constant","args":0}
            }}
        }},
        "body":{"instructions":[{"kind":"Effect","args":{"result":2,"operation":delay}}]}
    }}))
    .unwrap()
}

#[test]
fn scheduled_departure_count_reads_the_source_and_moves_the_successor() {
    let NodeAbility::Triggered(parent) =
        lower_ability(&mut Lowering::default(), &departure()).unwrap()
    else {
        panic!("departure observer");
    };
    assert!(parent.condition.is_some());
    assert_eq!(
        parent.trigger.captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
    );
    let [capture] = parent.body.program.captures.as_slice() else {
        panic!("one successor");
    };
    assert_eq!(capture.kind, CaptureKind::LastKnownReference);
    assert_eq!(capture.value_type, ValueType::Object);
    let NodeAbility::Triggered(child) = &parent.body.scheduled.as_ref().unwrap().ability else {
        panic!("step observer");
    };
    assert_eq!(child.trigger.spec.step, Some(crate::TriggerStep::End));
    let program = &child.body.program;
    assert_eq!(
        program
            .parameters
            .iter()
            .filter(|p| p.value_type == ValueType::Object)
            .count(),
        1
    );
    let mut blocks = vec![program.operations.as_slice()];
    let mut ops = Vec::new();
    while let Some(block) = blocks.pop() {
        for op in block {
            ops.push(op);
            blocks.extend(vizier_rules::register_flow::blocks(op));
        }
    }
    let literal = |register, expected| {
        ops.iter().any(|op| {
            matches!(op, Operation::ConstInt { out, value }
            if *out == register && *value == expected)
        })
    };
    let count = ops
        .iter()
        .find_map(|op| {
            if let Operation::Query {
                kind: QueryKind::ResolvingSourceCounterCount,
                inputs,
                out,
            } = op
            {
                assert!(literal(inputs[0], CounterKind::Charge.runtime_tag()));
                return Some(*out);
            }
            None
        })
        .unwrap();
    let amount = ops
        .iter()
        .find_map(|op| {
            if let Operation::CheckedSubtractFloorZero { out, left, right } = op
                && *left == count
                && literal(*right, 2)
            {
                return Some(*out);
            }
            None
        })
        .unwrap();
    assert!(ops.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CounteredObjectRelocation,
            inputs,
            ..
        } if literal(inputs[7], CounterKind::Charge.runtime_tag()) && inputs[8] == amount
    )));
}

#[test]
fn scheduled_departure_count_requires_a_departed_source() {
    let mut ability = departure();
    let ir::Ability::Triggered { event, .. } = &mut ability else {
        panic!("trigger");
    };
    let ir::EventSpec::ZoneChange { from, .. } = event else {
        panic!("zone change");
    };
    *from = Some(ir::EventZone::Hand);
    assert!(lower_ability(&mut Lowering::default(), &ability).is_err());
}
