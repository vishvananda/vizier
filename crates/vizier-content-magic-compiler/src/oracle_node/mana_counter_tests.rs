use super::CompilePath;
use oracle_ir_grammar::model::ir;

#[test]
fn depletion_land_node_programs_and_metadata_match_payment_contract() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"bfec4d0a-3792-4bc3-bae1-e639da5bb9a6", "name":"Land Cap",
        "layout":"normal", "mana_cost":"", "type_line":"Land",
        "oracle_text":"This land doesn't untap during your untap step if it has a depletion counter on it.\nAt the beginning of your upkeep, remove a depletion counter from this land.\n{T}: Add {W} or {U}. Put a depletion counter on this land.",
        "produced_mana":["U","W"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = node.unwrap();
    assert_eq!(
        crate::decode_static_restriction(&node.abilities[0].program),
        Ok(
            crate::StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: crate::UntapRestrictionSubject::SourceIfCounter {
                    counter: crate::CounterKind::Depletion
                }
            }
        )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn body() -> serde_json::Value {
    serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"AddMana","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"mana":{"ChooseOne":[{"Amount":{"color":"White","amount":{"kind":"Constant","args":1}}},{"Amount":{"color":"Blue","amount":{"kind":"Constant","args":1}}}]},"restriction":null}}}},
        {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"PutCounters","args":{"placements":[{"kind":{"Named":"DepletionCounter"},"amount":{"kind":"Constant","args":1},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}},"selection":null}]}}}}
    ]})
}

#[test]
fn immediate_mana_counter_operands_refuse_unsupported_payment_shapes() {
    let lower = |value: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        super::mana::source_counter_followup(&program)
    };
    assert!(lower(body()).is_some());
    let mut zero = body();
    zero["instructions"][0]["args"]["operation"]["args"]["mana"]["ChooseOne"][0]["Amount"]["amount"]
        ["args"] = 0.into();
    assert!(lower(zero).is_none());
    let mut recipient = body();
    recipient["instructions"][1]["args"]["operation"]["args"]["placements"][0]["recipients"]["args"]
        ["args"]["kind"] = "EventSubject".into();
    assert!(lower(recipient).is_none());
    let mut reversed = body();
    reversed["instructions"].as_array_mut().unwrap().reverse();
    assert!(lower(reversed).is_none());
    let mut restricted = body();
    restricted["instructions"][0]["args"]["operation"]["args"]["restriction"] =
        serde_json::json!({"CastSpell":{"kind":"Any"}});
    assert!(lower(restricted).is_none());
}

#[test]
fn source_counter_untap_guard_keeps_other_thresholds_as_a_program() {
    let mut value = serde_json::json!({"kind":"Conditional","args":{
        "condition":{"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"Counters","args":{"comparison":"Greater","kind":{"Named":"DepletionCounter"},"value":{"kind":"Constant","args":0}}}}},
        "otherwise":[], "then":[{"kind":"Static","args":{"affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},"changes":[{"kind":"Rule","args":{"UntapStep":{"behavior":"Skip","players":{"kind":"One","args":{"kind":"ControllerOf","args":{"kind":"Affected"}}}}}}],"kind":"Ordinary"}}]
    }});
    let lower = |value: serde_json::Value| {
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        super::frame::lower_ability(&mut super::context::Lowering::default(), &ability)
    };
    // The restriction itself holds "one or more" counters.
    assert!(matches!(
        lower(value.clone()),
        Ok(super::frame::NodeAbility::Static(_))
    ));
    value["args"]["condition"]["args"]["filter"]["args"]["value"]["args"] = 1.into();
    let Ok(super::frame::NodeAbility::Group(group)) = lower(value) else {
        panic!("another threshold needs a guard program");
    };
    assert_eq!(group.parts.len(), 1);
    assert!(group.parts[0].condition.is_some());
}
