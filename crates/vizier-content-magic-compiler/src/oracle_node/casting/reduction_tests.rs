use super::*;
use crate::oracle_node::CompilePath;
use serde_json::{Value, json};
use vizier_rules::Operation;

fn party() -> Value {
    json!({"kind":"PartySize", "args":{"kind":"AbilityController"}})
}

fn graveyard(filter: &Value) -> Value {
    json!({"kind":"CountObjects", "args":{"kind":"Zone", "args":{
        "scope":{"Players":{"players":{"kind":"One", "args":{"kind":"AbilityController"}}, "zone":"Graveyard"}},
        "kind":"Card", "filter":filter
    }}})
}

fn colors() -> Value {
    json!({"kind":"CountDistinct", "args":{
        "objects":{"kind":"Zone", "args":{"scope":{"Shared":"Battlefield"}, "kind":"Permanent",
            "filter":{"kind":"ControlledBy", "args":{"kind":"One", "args":{"kind":"AbilityController"}}}}},
        "property":"Colors"
    }})
}

fn constant(value: i64) -> Value {
    json!({"kind":"Constant", "args":value})
}

fn lower_value(value: &Value, color: &Value) -> Lowered<NodeAbility> {
    let ability: ir::Ability = serde_json::from_value(json!({"kind":"Casting", "args":{
        "ReduceCost":[{"amount":value, "color":color}]
    }}))
    .unwrap();
    let ir::Ability::Casting(ref rule) = ability else {
        unreachable!()
    };
    super::super::lower(&mut Lowering::default(), &ability, rule)
}

/// The printed amount of the counted reduction and its count program.
fn counted(value: &Value) -> (i64, vizier_rules::Program) {
    let NodeAbility::Group(group) = lower_value(value, &Value::Null).unwrap() else {
        panic!("one casting group");
    };
    assert_eq!(
        group.catalog,
        Some(("static.counted_cost", "cost.reduction.self_per_count"))
    );
    let part = &group.parts[0];
    let NodeAbility::Static(node) = &part.ability else {
        panic!("one static restriction");
    };
    assert!(node.effects.is_empty());
    assert!(vizier_content_magic::decode_static_cost_modifier(&node.program).is_ok());
    let [Operation::ConstInt { value: per, .. }, ..] = node.program.operations.as_slice() else {
        panic!("printed amount");
    };
    (*per, part.condition.clone().expect("count program"))
}

#[test]
fn distinct_mana_values_are_counted_once_in_the_casters_graveyard() {
    use vizier_rules::{ObjectMeasure, ObjectNumber, ObjectReduction, RegionKind};

    let cards = graveyard(&json!({"kind":"Any"}));
    let (per, program) = counted(&json!({"kind":"CountDistinct", "args":{
        "objects":cards["args"], "property":"ManaValues"
    }}));
    assert_eq!(per, 1);
    let controller = program.parameters[1];
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ResolveRegion { kind: RegionKind::Graveyard, owner: Some(owner), .. }
            if *owner == controller
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::AggregateObjects {
            measure: ObjectMeasure::Number(ObjectNumber::ManaValue),
            reduction: ObjectReduction::CountDistinct,
            ..
        }
    )));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
}

#[test]
fn every_count_is_one_read_only_program_of_the_spell_and_its_caster() {
    for value in [
        party(),
        graveyard(&json!({"kind":"CardType", "args":"Creature"})),
        graveyard(&json!({"kind":"CardType", "args":"Artifact"})),
        colors(),
        json!({"kind":"Add", "args":[party(), colors()]}),
    ] {
        let (per, program) = counted(&value);
        assert_eq!(per, 1);
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        let scaled = json!({"kind":"Multiply", "args":[constant(2), value]});
        assert_eq!(counted(&scaled), (2, program));
    }
}

#[test]
fn counted_reduction_refuses_other_players_zero_scales_and_two_amounts() {
    for value in [
        json!({"kind":"PartySize", "args":{"kind":"Active"}}),
        json!({"kind":"Multiply", "args":[constant(0), party()]}),
        json!({"kind":"Multiply", "args":[constant(-1), party()]}),
        json!({"kind":"EventActivationX"}),
        json!({"kind":"AnnouncedX"}),
    ] {
        assert!(lower_value(&value, &Value::Null).is_err(), "{value}");
    }
    let ability: ir::Ability = serde_json::from_value(json!({"kind":"Casting", "args":{
        "ReduceCost":[{"amount":party(), "color":"Blue"}, {"amount":party(), "color":null}]
    }}))
    .unwrap();
    let ir::Ability::Casting(ref rule) = ability else {
        unreachable!()
    };
    assert!(super::super::lower(&mut Lowering::default(), &ability, rule).is_err());
}

/// Rule 118.7c: a counted reduction can remove colored mana.
#[test]
fn a_counted_reduction_of_colored_mana_multiplies_its_units() {
    let NodeAbility::Group(group) = lower_value(&party(), &json!("Blue")).unwrap() else {
        panic!("one casting group");
    };
    let NodeAbility::Static(node) = &group.parts[0].ability else {
        panic!("one static restriction");
    };
    assert!(matches!(
        vizier_content_magic::decode_static_cost_modifier(&node.program),
        Ok(
            vizier_content_magic::StaticCostModifier::SelfSpellReductionByCount {
                generic: 0,
                colored: Some(vizier_content_magic::ColoredCostReduction {
                    units: [0, 1, 0, 0, 0],
                    spills_into_generic: true,
                }),
                ..
            }
        )
    ));
}

#[test]
fn printed_counted_reduction_uses_node_path_and_links() {
    let source: crate::CardSource = serde_json::from_value(json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f083", "name":"Ghoultree",
        "layout":"normal", "mana_cost":"{7}{G}", "type_line":"Creature — Treefolk Zombie",
        "power":"10", "toughness":"10", "keywords":[],
        "oracle_text":"This spell costs {1} less to cast for each creature card in your graveyard."
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.syntax_form, "static.counted_cost");
    assert_eq!(ability.mechanic_id, "cost.reduction.self_per_count");
    assert!(ability.spec.additional_costs.is_empty());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
