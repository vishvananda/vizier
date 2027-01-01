//! The creating event supplies exactly one battlefield predecessor.
//! Payment gates the registration, and entry operands reuse that reference.

use super::{ActionKind, Lowering, Operation, ValueType, ir};
use crate::oracle_node::frame::{NodeAbility, lower_ability};
use serde_json::{Value, json};
use vizier_rules::{CaptureKind, IntegerDivisionRounding, ProposalKind, QueryKind};

fn delayed_copy(counters: &Value) -> Value {
    let creation = json!({"kind":"CreateTokens","args":{
        "entry":{"controller":null,"counters":counters,"states":[],"tapped":false},
        "players":{"kind":"One","args":{"kind":"AbilityController"}},
        "tokens":[{
            "amount":{"kind":"Constant","args":1},
            "recipe":{"Copy":{"exceptions":[],"object":{"kind":"EventSubject"}}},
            "words":"CreatingEffect"
        }]
    }});
    let delay = json!({"kind":"CreateDelayedTrigger","args":{
        "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},
        "start":"Immediately","expires":null,"intervening_if":null,
        "body":{"instructions":[{"kind":"Effect","args":{"result":2,"operation":creation}}]}
    }});
    json!({"kind":"Effect","args":{"result":1,"operation":delay}})
}

fn parent(event: &Value, condition: &Value, instructions: &Value) -> ir::Ability {
    serde_json::from_value(json!({"kind":"Triggered","args":{
        "event":event, "intervening_if":condition,
        "announcement":{"modes":null,"targets":[]},
        "limits":{"per_turn":null,"total":null},"resolution_exception":null,
        "body":{"instructions":instructions}
    }}))
    .unwrap()
}

fn sacrifice(receipt: u32) -> ir::Ability {
    let source = json!({"kind":"SameObject","args":{"kind":"Source"}});
    let other = json!({"kind":"AllOf","args":[
        {"kind":"CardType","args":"Artifact"},{"kind":"Not","args":source}
    ]});
    let players = json!({"kind":"One","args":{"kind":"AbilityController"}});
    let event = json!({"AnyOf":[
        {"Player":{"event":"Sacrifices","objects":other,"players":players}},
        {"Player":{"event":"Sacrifices","objects":source,"players":players}}
    ]});
    let payment = json!({"kind":"PayCost","args":{
        "cost":{"parts":[{"Mana":[{"Generic":2}]}]},
        "optional":true,"player":{"kind":"AbilityController"}
    }});
    parent(
        &event,
        &Value::Null,
        &json!([
            {"kind":"Effect","args":{"result":0,"operation":payment}},
            {"kind":"If","args":{
                "condition":{"kind":"PaymentChosen","args":receipt},
                "otherwise":{"instructions":[]},
                "then":{"instructions":[delayed_copy(&json!([]))]}
            }}
        ]),
    )
}

#[test]
fn paid_sacrifice_schedules_only_the_event_subject() {
    assert!(lower_ability(&mut Lowering::default(), &sacrifice(3)).is_err());
    let NodeAbility::Triggered(creator) =
        lower_ability(&mut Lowering::default(), &sacrifice(0)).unwrap()
    else {
        panic!("sacrifice trigger")
    };
    assert_eq!(
        creator.trigger.spec.subject,
        crate::TriggerSubject::SourceOrMatching
    );
    assert!(
        creator
            .body
            .payment
            .as_ref()
            .is_some_and(|payment| payment.effect_on == crate::ResolutionPaymentOutcome::Paid)
    );
    assert_eq!(
        creator.trigger.captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangePredecessor].as_slice())
    );
    let [capture] = creator.body.program.captures.as_slice() else {
        panic!("one departing object")
    };
    assert_eq!(
        capture.tag,
        vizier_content_magic::SCHEDULED_PREDECESSOR_CAPTURE
    );
    assert_eq!(capture.kind, CaptureKind::LastKnownReference);
    let NodeAbility::Triggered(child) = &creator.body.scheduled.as_ref().unwrap().ability else {
        panic!("scheduled trigger")
    };
    assert_eq!(child.trigger.spec.step, Some(crate::TriggerStep::End));
    assert!(child.body.program.operations.iter().any(
        |op| matches!(op, Operation::ProposeEvent {kind:ProposalKind::CreateTokenCopy, inputs}
            if inputs[0].value_type == ValueType::Object)
    ));
}

#[test]
fn entry_count_and_copy_share_the_predecessor() {
    let counter = json!({"PowerToughness":[1,1]});
    let event = json!({"ZoneChange":{
        "from":"Battlefield","to":"Graveyard",
        "objects":{"kind":"SameObject","args":{"kind":"Source"}}
    }});
    let condition = json!({"kind":"ObjectMatches","args":{
        "object":{"kind":"Source"},
        "filter":{"kind":"Counters","args":{
            "comparison":"GreaterOrEqual","kind":counter,"value":{"kind":"Constant","args":2}
        }}
    }});
    let count = json!({"kind":"CountCounters","args":{
        "kind":counter, "information":"CurrentOrLastKnown",
        "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"EventSubject"}}}
    }});
    let half = json!({"kind":"Divide","args":{
        "numerator":count,"denominator":{"kind":"Constant","args":2},"rounding":"Down"
    }});
    let trigger = parent(
        &event,
        &condition,
        &json!([delayed_copy(&json!([[counter, half]]))]),
    );
    let NodeAbility::Triggered(creator) =
        lower_ability(&mut Lowering::default(), &trigger).unwrap()
    else {
        panic!("death trigger")
    };
    assert!(creator.condition.is_some());
    assert_eq!(
        creator.trigger.captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangePredecessor].as_slice())
    );
    let NodeAbility::Triggered(child) = &creator.body.scheduled.as_ref().unwrap().ability else {
        panic!("scheduled trigger")
    };
    assert_eq!(child.trigger.spec.step, Some(crate::TriggerStep::End));
    let ops = &child.body.program.operations;
    let (reference, amount) = ops
        .iter()
        .find_map(|op| {
            if let Operation::Query {
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs,
                out,
            } = op
            {
                Some((inputs[0], *out))
            } else {
                None
            }
        })
        .unwrap();
    let half_count =
        ops.iter()
            .find_map(|op| {
                if let Operation::CheckedDivide {
                    rounding: IntegerDivisionRounding::Floor,
                    dividend,
                    divisor,
                    out,
                } = op
                {
                    assert_eq!(*dividend, amount);
                    assert!(ops.iter().any(
                        |op| matches!(op, Operation::ConstInt {out, value:2} if out == divisor)
                    ));
                    Some(*out)
                } else {
                    None
                }
            })
            .unwrap();
    assert!(ops.iter().any(|op| matches!(op, Operation::ApplyAction {
            kind:ActionKind::CreateTokensWithEntryCounters,inputs,..
        } if inputs[4] == half_count && inputs[5] == reference)));
}
