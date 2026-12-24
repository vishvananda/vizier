#[test]
fn rock_hydra_point_prevention_compiles_to_counter_restriction() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{CounterKind, StaticOperation, decode_static_operation};
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id":"aff84707-f5f8-4f53-869e-feec78da8d8d", "name":"Rock Hydra",
        "layout":"normal", "mana_cost":"{X}{R}{R}", "type_line":"Creature — Hydra",
        "oracle_text":"This creature enters with X +1/+1 counters on it.\nFor each 1 damage that would be dealt to this creature, if it has a +1/+1 counter on it, remove a +1/+1 counter from it and prevent that 1 damage.\n{R}: Prevent the next 1 damage that would be dealt to this creature this turn.\n{R}{R}{R}: Put a +1/+1 counter on this creature. Activate only during your upkeep.",
        "power":"0", "toughness":"0"
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert!(card.abilities.iter().any(|ability| matches!(
        decode_static_operation(&ability.program),
        Ok(StaticOperation::CounterBackedSelfPrevention {
            counter: CounterKind::PlusOnePlusOne
        })
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn point_prevention_refuses_mismatched_counter_and_event() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Replacement","args":{
        "active":"Battlefield",
        "event":{"EachPoint":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Objects":{"kind":"SameObject","args":{"kind":"Source"}}},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}}},
        "body":{"instructions":[{"kind":"If","args":{
            "condition":{"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"Counters","args":{"kind":{"PowerToughness":[1,1]},"comparison":"Greater","value":{"kind":"Constant","args":0}}}}},
            "otherwise":{"instructions":[]},
            "then":{"instructions":[
                {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"RemoveCounters","args":{"removals":[{"player":{"kind":"AbilityController"},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}},"kind":{"PowerToughness":[1,1]},"amount":{"Count":{"Exactly":{"kind":"Constant","args":1}}},"selection":null}]}}}},
                {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}}}}
            ]}
        }}]}
    }});
    for edit in 0..4 {
        let mut input = base.clone();
        if edit == 1 {
            input["args"]["body"]["instructions"][0]["args"]["then"]["instructions"][0]["args"]["operation"]
                ["args"]["removals"][0]["kind"] = serde_json::json!({"PowerToughness":[-1,-1]});
        }
        if edit == 2 {
            input["args"]["event"]["EachPoint"]["Damage"]["kind"] = serde_json::json!("Combat");
        }
        if edit == 3 {
            input["args"]["body"]["instructions"][0]["args"]["otherwise"]["instructions"] = serde_json::json!([{ "kind":"Effect", "args":{"result":0,"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}}}}]);
        }
        let ability: ir::Ability = serde_json::from_value(input).unwrap();
        let result = super::replacement::lower_replacement(
            &mut super::context::Lowering::default(),
            &ability,
        );
        assert_eq!(result.is_ok(), edit == 0, "edit {edit}");
    }
}
