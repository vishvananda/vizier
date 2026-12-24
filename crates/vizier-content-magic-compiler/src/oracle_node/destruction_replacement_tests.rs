#[test]
fn pyramids_destruction_replacement_compiles_as_a_locked_one_use_effect() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"da2f0d16-3cb4-492d-8535-52a31dbae95e", "name":"Pyramids",
        "layout":"normal", "mana_cost":"{6}", "type_line":"Artifact",
        "oracle_text":"{2}: Choose one —\n• Destroy target Aura attached to a land.\n• The next time target land would be destroyed this turn, remove all damage marked on it instead."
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
    let modes = &card.abilities[0].modes;
    assert_eq!(modes.len(), 2);
    assert!(matches!(
        crate::decode_created_replacement(&modes[1].program),
        Some(crate::CreatedReplacement::DestructionRemoveDamage { .. })
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn destruction_replacement_rejects_wrong_lifetime_and_subject() {
    use crate::oracle_node::bindings::{Extent, Scope};
    use crate::oracle_node::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{Capability, Operation, ValueType};
    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Object":{"event":"Destroyed","objects":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}}}},
        "limit":"NextOccurrence","duration":"EndOfTurn",
        "body":{"instructions":[
            {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}}}},
            {"kind":"Effect","args":{"result":4_294_967_293_u32,"operation":{"kind":"Keyword","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"action":{"RemoveAllDamage":{"object":{"kind":"EventSubject"}}}}}}}
        ]}
    }});
    for variant in 0..4 {
        let mut json = base.clone();
        if variant == 1 {
            json["args"]["limit"] = serde_json::json!("UntilExpired");
        }
        if variant == 2 {
            json["args"]["duration"] = serde_json::json!("Indefinite");
        }
        if variant == 3 {
            json["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["action"]["RemoveAllDamage"]
                ["object"] = serde_json::json!({"kind":"Source"});
        }
        let operation: ir::Operation = serde_json::from_value(json).unwrap();
        if let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        {
            let mut scope = Scope {
                extent: Extent::Whole,
                final_step: true,
                created_replacement_frame: Some(true),
                ..Scope::default()
            };
            let target = scope.emitter.target(ValueType::Target);
            scope.bindings.bind_target(0, 0, target, true);
            scope.emitter.require(Capability::TargetValidation);
            scope.emitter.push_prelude(Operation::ValidateTarget {
                target,
                target_spec: 1,
            });
            let result = crate::oracle_node::replacement::create(
                &mut Lowering::default(),
                &mut scope,
                &operation,
                event,
                limit,
                duration,
                body,
            );
            assert_eq!(result.is_ok(), variant == 0);
            if variant == 0 {
                let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
                assert!(matches!(
                    crate::decode_created_replacement(&program),
                    Some(crate::CreatedReplacement::DestructionRemoveDamage { .. })
                ));
            }
        } else {
            panic!("expected replacement");
        }
    }
}
