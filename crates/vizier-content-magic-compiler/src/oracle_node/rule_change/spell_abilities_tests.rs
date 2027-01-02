//! Counted bounds of standing spell ability grants.

use super::*;
use serde_json::{Value, json};
use vizier_rules::{IntegerComparison, ObjectNumber, ObjectPredicate};

#[test]
fn combat_keyword_grants_require_a_fixed_cost_and_caster() {
    for (mechanic, subtype, symbols, expected) in [
        (
            "Prowl",
            "Dinosaur",
            json!([{"Generic":2}, {"Color":"Red"}]),
            SpellAbility::Prowl([2, 0, 0, 0, 1, 0, 0]),
        ),
        (
            "Freerunning",
            "Assassin",
            json!([{"Color":"Black"}, {"Color":"Black"}]),
            SpellAbility::Freerunning([0, 0, 0, 2, 0, 0, 0]),
        ),
    ] {
        let mut spells = json!({"Objects":{"kind":"Zone","args":{
            "scope":{"Shared":"Stack"}, "kind":"Spell",
            "filter":{"kind":"AllOf","args":[
                {"kind":"Subtype","args":subtype},
                {"kind":"Cast","args":{
                    "by":{"kind":"One","args":{"kind":"AbilityController"}},"from":null
                }}
            ]}
        }}});
        let changes = |symbols: Value| -> Vec<ir::Change> {
            serde_json::from_value(json!([{"kind":"GrantAbility","args":{
                "kind":"Mechanic","args":{
                    "mechanic":mechanic,"cost":{"parts":[{"Mana":symbols}]},
                    "amount":null,"filter":null
                }
            }}]))
            .unwrap()
        };
        let valid = changes(symbols);
        let program = lower_subjects(spells.clone(), &valid).unwrap().unwrap();
        let [
            ..,
            Operation::ChangeSpell {
                next: Some(next),
                changes: granted,
                ..
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("standing spell grant");
        };
        assert_eq!(granted.as_slice(), &[SpellChange::GrantAbility(expected)]);
        assert_eq!(
            next.standing.unwrap().players,
            ProhibitedPlayers::Controller
        );
        assert!(next.predicate.is_some());
        assert!(lower_subjects(spells.clone(), &grant(mechanic)).is_none());
        for bad in [json!([]), json!(["X"]), json!([{"Generic":256}])] {
            assert!(lower_subjects(spells.clone(), &changes(bad)).is_none());
        }
        spells["Objects"]["args"]["filter"] = json!({"kind":"Subtype","args":subtype});
        assert!(lower_subjects(spells, &valid).is_none());
    }
}

fn subjects() -> Value {
    json!({"Objects": {"kind": "Zone", "args": {
        "scope": {"Shared": "Stack"}, "kind": "Spell",
        "filter": {"kind": "AllOf", "args": [
            {"kind": "Cast", "args": {
                "by": {"kind": "One", "args": {"kind": "AbilityController"}},
                "from": {"Players": {
                    "zone": "Hand",
                    "players": {"kind": "One", "args": {"kind": "AbilityController"}}
                }}
            }},
            {"kind": "Property", "args": {
                "property": "ManaValue", "test": {"kind": "Compare", "args": {
                    "comparison": "LessOrEqual", "value": {"kind": "EventHistory", "args": {
                        "window": "ThisTurn", "measure": "TotalAmount", "event": {"Player": {
                            "event": "LosesLife", "objects": null,
                            "players": {"kind": "OpponentsOf", "args": {"kind": "AbilityController"}}
                        }}
                    }}
                }}
            }}
        ]}
    }}})
}

fn grant(mechanic: &str) -> Vec<ir::Change> {
    serde_json::from_value(json!([{"kind": "GrantAbility", "args": {
        "kind": "Mechanic", "args": {
            "mechanic": mechanic, "cost": null, "amount": null, "filter": null
        }
    }}]))
    .unwrap()
}

fn lower_subjects(value: Value, changes: &[ir::Change]) -> Option<Lowered<Program>> {
    let affected: ir::EffectSubjects = serde_json::from_value(value).unwrap();
    lower_set(&mut Lowering::default(), &affected, changes)
}

#[test]
fn counted_cascade_preserves_caster_origin_and_single_bound() {
    let program = lower_subjects(subjects(), &grant("Cascade"))
        .unwrap()
        .unwrap();
    assert_eq!(program.kind, ProgramKind::ContinuousContribution);
    assert_eq!(program.parameters.len(), 2);
    assert_eq!(program.parameters[0].value_type, ValueType::Object);
    assert_eq!(program.parameters[1].value_type, ValueType::Player);
    let [
        prefix @ ..,
        Operation::ChangeSpell {
            inputs,
            next: Some(next),
            changes,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("{:?}", program.operations)
    };
    assert!(
        matches!(inputs.as_slice(), [input] if input.value_type == ValueType::Int
        && !program.parameters.contains(input))
    );
    assert_eq!(
        next.predicate,
        Some(ObjectPredicate::CompareInput {
            number: ObjectNumber::ManaValue,
            comparison: IntegerComparison::LessThanOrEqual,
            input: 0,
        })
    );
    assert_eq!(
        next.standing,
        Some(StandingSpells {
            players: ProhibitedPlayers::Controller,
            frequency: SpellFrequency::Every,
            origin: Some(CastOrigin::Hand),
            span: StandingSpan::Static,
        })
    );
    assert!(!next.this_turn);
    assert_eq!(next.origin, None);
    assert_eq!(
        changes.as_slice(),
        [SpellChange::GrantAbility(SpellAbility::Cascade)]
    );
    let mut read = program.clone();
    read.kind = ProgramKind::TriggerCondition;
    read.operations = prefix.to_vec();
    read.operations.push(Operation::Return);
    assert!(vizier_content_magic::guards_declared_rule(&read));
    let prefix_debug = format!("{prefix:?}");
    assert!(prefix_debug.contains("PlayerFact"), "{prefix_debug}");
    assert!(prefix_debug.contains("ForEach"), "{prefix_debug}");
    assert!(prefix_debug.contains("CheckedAdd"), "{prefix_debug}");
}

#[test]
fn counted_grant_refuses_other_shapes_and_candidate_reads() {
    let mut cases = Vec::new();
    let mut wrong_zone = subjects();
    wrong_zone["Objects"]["args"]["filter"]["args"][0]["args"]["from"]["Players"]["zone"] =
        json!("Graveyard");
    cases.push((wrong_zone, grant("Cascade")));
    let mut other_caster = subjects();
    other_caster["Objects"]["args"]["filter"]["args"][0]["args"]["by"] =
        json!({"kind": "OpponentsOf", "args": {"kind": "AbilityController"}});
    cases.push((other_caster, grant("Cascade")));
    let mut wrong_comparison = subjects();
    wrong_comparison["Objects"]["args"]["filter"]["args"][1]["args"]["test"]["args"]["comparison"] =
        json!("GreaterOrEqual");
    cases.push((wrong_comparison, grant("Cascade")));
    let mut occurrence = subjects();
    occurrence["Objects"]["args"]["filter"]["args"][1]["args"]["test"]["args"]["value"]["args"]["measure"] =
        json!("Occurrences");
    cases.push((occurrence, grant("Cascade")));
    let mut candidate = subjects();
    candidate["Objects"]["args"]["filter"]["args"][1]["args"]["test"]["args"]["value"] =
        serde_json::to_value(ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Candidate,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        })
        .unwrap();
    cases.push((candidate, grant("Cascade")));
    cases.push((subjects(), grant("Storm")));
    let mut subtype = subjects();
    subtype["Objects"]["args"]["filter"]["args"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind": "Subtype", "args": "Wizard"}));
    cases.push((subtype, grant("Cascade")));
    for (affected, changes) in cases {
        let result = lower_subjects(affected, &changes);
        assert!(!matches!(&result, Some(Ok(_))), "{result:?}");
    }
    // An ordinary printed bound retains its existing path.
    let mut printed = subjects();
    printed["Objects"]["args"]["filter"]["args"][1]["args"]["test"]["args"]["value"] =
        json!({"kind": "Constant", "args": 3});
    assert!(matches!(
        lower_subjects(printed, &grant("Cascade")),
        Some(Ok(_))
    ));

    // A standalone numeric filter still has no owner for the computed input.
    let affected: ir::EffectSubjects = serde_json::from_value(subjects()).unwrap();
    let ir::EffectSubjects::Objects(ir::ObjectSet::Zone { filter, .. }) = affected else {
        panic!("expected spell zone");
    };
    let ir::ObjectFilter::AllOf(parts) = filter else {
        panic!("expected conjunction")
    };
    let mut lowering = Lowering::default();
    assert!(filter::lower_filter(&mut lowering, &mut Scope::default(), &parts[1]).is_err());
    let refusals = lowering.into_refusals();
    assert_eq!(refusals[0].form, "NumberTest::Compare");
    assert_eq!(
        refusals[0].capability,
        NodeCapability::Engine("computed bound in a filter that the engine evaluates alone")
    );
}

fn first_cast(spells: &Value) -> Value {
    json!({"Objects": {"kind": "Zone", "args": {
        "scope": {"Shared": "Stack"}, "kind": "Spell",
        "filter": {"kind": "NthCast", "args": {
            "by": {"kind": "One", "args": {"kind": "AbilityController"}},
            "ordinal": {"kind": "Constant", "args": 1},
            "scope": "Turn",
            "spells": spells
        }}
    }}})
}

#[test]
fn first_cast_origin_is_relative_to_the_candidate_caster() {
    let excluded = json!({"kind": "Not", "args": {"kind": "Cast", "args": {
        "by": null,
        "from": {"Players": {"zone": "Hand", "players": {
            "kind": "One", "args": {"kind": "CasterOf", "args": {"kind": "Candidate"}}
        }}}
    }}});
    let mut subject = first_cast(&excluded);
    let program = lower_subjects(subject.clone(), &grant("Demonstrate"))
        .unwrap()
        .unwrap();
    assert!(
        matches!(vizier_content_magic::decode_static_restriction(&program),
        Ok(vizier_content_magic::StaticRestriction::SpellRule {
            rule: StandingSpells {
                players: ProhibitedPlayers::Controller,
                frequency: SpellFrequency::FirstEachTurn,
                origin: Some(CastOrigin::OutsideHand),
                span: StandingSpan::Static,
            },
            predicate: None,
            changes,
            ..
        }) if changes == [SpellChange::GrantAbility(SpellAbility::Demonstrate)])
    );
    assert_eq!(
        CastOrigin::from_tag(CastOrigin::OutsideHand.tag()),
        Some(CastOrigin::OutsideHand)
    );
    assert_eq!(CastOrigin::from_tag(255), None);
    subject["Objects"]["args"]["filter"]["args"]["ordinal"]["args"] = json!(2);
    assert!(lower_subjects(subject, &grant("Demonstrate")).is_none_or(|result| result.is_err()));
}

#[test]
fn first_paid_cast_constrains_the_word_and_the_granted_ability() {
    let subject = first_cast(&json!({"kind": "ManaSpentFrom", "args":
        {"kind": "Subtype", "args": "Treasure"}}));
    let mut program = lower_subjects(subject.clone(), &grant("Cascade"))
        .unwrap()
        .unwrap();
    assert!(
        matches!(vizier_content_magic::decode_static_restriction(&program),
        Ok(vizier_content_magic::StaticRestriction::SpellRule {
            rule: StandingSpells { frequency: SpellFrequency::FirstEachTurn, .. },
            predicate: Some(ObjectPredicate::ManaSpentFrom { activation: false, source }),
            words, ..
        }) if *source == ObjectPredicate::Subtype(0) && words == ["Treasure"])
    );
    let Operation::ConstSubtype { value, .. } = &mut program.operations[0] else {
        panic!("expected source subtype");
    };
    *value = "Food".into();
    assert!(vizier_content_magic::decode_static_restriction(&program).is_err());
    assert!(lower_subjects(subject, &grant("Convoke")).is_none_or(|result| result.is_err()));
}
