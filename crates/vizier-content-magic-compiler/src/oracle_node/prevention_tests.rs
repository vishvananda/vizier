//! General prevention effects that one resolution creates (rule 615).

use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

use super::bindings::{Extent, Resolution, Scope};
use super::context::Lowering;

/// Prevent all damage to `recipients` this turn, with target slot 3 bound.
fn prevention(recipients: &Value) -> Value {
    json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any",
            "recipients":recipients,"source_kind":"Any","sources":{"kind":"Any"},
            "subject":"Recipient"}},
        "limit":"UntilExpired","duration":"EndOfTurn",
        "body":{"instructions":[{"kind":"Effect","args":{"result":8,
            "operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}}}}]}
    }})
}

/// The action that `json` lowers to, or `None` when it is refused.
fn lowered(json: Value, spell_mode: bool) -> Option<Vec<ActionKind>> {
    let operation: ir::Operation = serde_json::from_value(json).expect("operation");
    let ir::Operation::CreateReplacement {
        event,
        limit,
        duration,
        body,
    } = &operation
    else {
        panic!("replacement")
    };
    let mut scope = Scope {
        resolution: Resolution::Activated,
        extent: Extent::Whole,
        final_step: true,
        spell_mode,
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(3, 0, target, true);
    super::replacement::create(
        &mut Lowering::default(),
        &mut scope,
        &operation,
        event,
        limit,
        duration,
        body,
    )
    .ok()?;
    let program = scope.emitter.finish(ProgramKind::Resolution);
    Some(
        program
            .operations
            .iter()
            .filter_map(|operation| {
                if let Operation::ApplyAction { kind, .. } = operation {
                    Some(*kind)
                } else {
                    None
                }
            })
            .collect(),
    )
}

fn creatures_you_control() -> Value {
    json!({"Objects":{"kind":"AllOf","args":[
        {"kind":"CardType","args":"Creature"},
        {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
    ]}})
}

#[test]
fn described_recipients_are_stored_and_modal_sets_refuse() {
    let described = Some(vec![ActionKind::CreateDamageEffect]);
    assert_eq!(
        lowered(prevention(&creatures_you_control()), false),
        described
    );
    // A color word follows the text changes that the effect stores.
    let white = json!({"Objects":{"kind":"Color","args":"White"}});
    assert_eq!(lowered(prevention(&white), false), described);
    // The stored effect names the program of the mode that made it.
    assert_eq!(
        lowered(prevention(&creatures_you_control()), true),
        described
    );
}

#[test]
fn bound_recipient_takes_partial_prevention_and_refuses_the_source_role() {
    let target = json!({"Objects":{"kind":"SameObject",
        "args":{"kind":"Target","args":{"slot":3,"index":0}}}});
    let base = prevention(&target);
    assert_eq!(
        lowered(base.clone(), false),
        Some(vec![ActionKind::CreateDamageEffect])
    );
    let mut partial = base.clone();
    partial["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"] =
        json!({"PreventDamage":{"UpTo":{"kind":"Constant","args":1}}});
    assert_eq!(
        lowered(partial.clone(), false),
        Some(vec![ActionKind::CreateDamageEffect])
    );
    // A shared amount is spent only by prevention of all of each part.
    partial["args"]["limit"] = json!({"TotalDamage":{"kind":"Constant","args":3}});
    assert_eq!(lowered(partial, false), None);
    let mut dealt_by_subject = base.clone();
    dealt_by_subject["args"]["event"]["Damage"]["subject"] = json!("Source");
    assert_eq!(lowered(dealt_by_subject, false), None);
    let mut lasting = base;
    lasting["args"]["duration"] = json!("Indefinite");
    assert_eq!(lowered(lasting, false), None);
}

#[test]
fn life_rider_reads_only_this_prevention_for_the_controller() {
    let mut base = prevention(&json!({"Target":{"slot":3,"index":0}}));
    base["args"]["limit"] = json!({"TotalDamage":{"kind":"Constant","args":3}});
    base["args"]["body"]["instructions"]
        .as_array_mut()
        .expect("body")
        .push(
            json!({"kind":"Effect","args":{"result":9,"operation":{"kind":"GainLife","args":{
            "players":{"kind":"One","args":{"kind":"AbilityController"}},
            "amount":{"kind":"Performed","args":8}}}}}),
        );
    assert_eq!(
        lowered(base.clone(), false),
        Some(vec![ActionKind::CreateDamageEffect])
    );
    // A rider that no operand states runs as the body of the event.
    let mut everyone = base.clone();
    everyone["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["players"] =
        json!({"kind":"All"});
    assert!(lowered(everyone, false).is_some());
    let amount = |value: Value| {
        let mut changed = base.clone();
        changed["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["amount"] = value;
        lowered(changed, false)
    };
    assert!(amount(json!({"kind":"Constant","args":3})).is_some());
    // The result of an instruction that has not run yet has no value.
    assert_eq!(amount(json!({"kind":"Performed","args":9})), None);
}

#[test]
fn counter_rider_names_the_protected_creature() {
    let mut base = prevention(&json!({"Objects":{"kind":"SameObject",
        "args":{"kind":"Target","args":{"slot":3,"index":0}}}}));
    base["args"]["body"]["instructions"]
        .as_array_mut()
        .expect("body")
        .push(
            json!({"kind":"Effect","args":{"result":9,"operation":{"kind":"PutCounters","args":{
            "placements":[{
                "recipients":{"kind":"Objects","args":{"kind":"One",
                    "args":{"kind":"Target","args":{"slot":3,"index":0}}}},
                "kind":{"PowerToughness":[1,1]},
                "amount":{"kind":"Performed","args":8},"selection":null}]}}}}),
        );
    assert_eq!(
        lowered(base.clone(), false),
        Some(vec![ActionKind::CreateDamageEffect])
    );
    let placed = |field: &str, value: Value| {
        let mut changed = base.clone();
        changed["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["placements"][0]
            [field] = value;
        lowered(changed, false)
    };
    // Counters of another kind, or on another object, are the body of the
    // event, not its rider.
    assert!(placed("kind", json!({"PowerToughness":[0,1]})).is_some());
    assert!(
        placed(
            "recipients",
            json!({"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}}),
        )
        .is_some()
    );
    // "That many" of the damage itself goes with prevention of all of it.
    base["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["placements"][0]["amount"] =
        json!({"kind":"EventAmount"});
    assert_eq!(
        lowered(base.clone(), false),
        Some(vec![ActionKind::CreateDamageEffect])
    );
    for limit in [
        json!("NextOccurrence"),
        json!({"TotalDamage":{"kind":"Constant","args":3}}),
    ] {
        let mut changed = base.clone();
        changed["args"]["limit"] = limit;
        assert_eq!(lowered(changed, false), None);
    }
}
