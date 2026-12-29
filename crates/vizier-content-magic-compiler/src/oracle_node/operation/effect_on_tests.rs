use super::*;

#[test]
fn creature_damage_protection_compiles_to_deployed_action() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000dc11",
        "name":"Damage Probe", "layout":"normal", "mana_cost":"{X}{R}",
        "type_line":"Sorcery", "keywords":[],
        "oracle_text":"Damage Probe deals X damage to any target. If Damage Probe would deal damage to a creature, that damage can't be prevented or dealt instead to another permanent or player."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let program = &card.abilities[0].program;
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::DealTargetDamageUnpreventableIfCreature, inputs, .. }
            if inputs.len() == 2 && inputs[0].value_type == ValueType::Target && inputs[1].value_type == ValueType::Int)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn creature_damage_protection_refuses_other_operand_and_damage() {
    let mut operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"EffectOn","args":{"subject":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
        "effects":[{"kind":"Term","args":{"family":"SpellEffect","form":"DamageToPermanentsCantBePreventedOrRedirected",
        "operands":[{"kind":"Objects","args":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"CardType","args":"Creature"}}}}]}}],"until":null}
    })).unwrap();
    let mut scope = Scope {
        resolution: super::super::bindings::Resolution::Spell,
        ..Scope::default()
    };
    lower_operation(&mut Lowering::default(), &mut scope, &operation).unwrap();
    let damage: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"DealDamage","args":{"source":{"kind":"Source"},"recipients":{"kind":"Targets","args":0},
        "amount":{"kind":"Constant","args":2},"preventable":true,"rider":null,"additional":[]}
    })).unwrap();
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &damage).is_err());
    if let ir::Operation::EffectOn { until, .. } = &mut operation {
        *until = Some(ir::Duration::EndOfTurn);
    }
    assert!(lower_operation(&mut Lowering::default(), &mut Scope::default(), &operation).is_err());
}

#[test]
fn phasing_refuses_unbound_subject_and_wrong_duration() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"EffectOn", "args": {
            "subject":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
            "effects":[{"kind":"Vocabulary","args":{"family":"PhasedOutEffect","form":"TapAsPhasesIn"}}],
            "until":{"WhileOnBattlefield":{"kind":"Source"}}
        }
    })).unwrap();
    assert!(lower_operation(&mut Lowering::default(), &mut Scope::default(), &operation).is_err());
    let mut wrong = operation.clone();
    if let ir::Operation::EffectOn { until, .. } = &mut wrong {
        *until = Some(ir::Duration::EndOfTurn);
    } else {
        panic!("expected effect on");
    }
    assert!(lower_operation(&mut Lowering::default(), &mut Scope::default(), &wrong).is_err());
}

#[test]
fn mixed_zone_literal_color_uses_the_color_contribution() {
    use crate::oracle_node::CompilePath;
    for color in ["white", "blue", "black", "red", "green"] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000dc12",
            "name":"Mixed Color Probe", "layout":"normal", "mana_cost":"{0}",
            "type_line":"Instant", "oracle_text":format!("Target spell or permanent becomes {color} until end of turn.")
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        assert!(
            card.abilities
                .iter()
                .flat_map(|ability| &ability.continuous_programs)
                .any(|program| matches!(
                    vizier_content_magic::decode_static_operation(program),
                    Ok(vizier_content_magic::StaticOperation::SetColorSet(_))
                ))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn mixed_zone_color_refuses_forged_operands_and_unbound_targets() {
    let original = serde_json::json!({
        "kind":"EffectOn", "args":{
            "subject":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
            "effects":[{"kind":"Term","args":{"family":"SpellOrPermanentEffect","form":"SetColor",
                "operands":[{"kind":"Term","args":{"family":"SettableColor","form":"SimpleColorList",
                    "operands":[{"kind":"Vocabulary","args":{"family":"SimpleColor","form":"White"}}]}}]}}],
            "until":"EndOfTurn"
        }
    });
    let mut cases = Vec::new();
    let mut wrong = original.clone();
    wrong["args"]["until"] = serde_json::json!("Indefinite");
    cases.push(wrong);
    let mut wrong = original.clone();
    wrong["args"]["effects"][0]["args"]["operands"][0]["args"]["operands"][0]["args"]["form"] =
        serde_json::json!("Colorless");
    cases.push(wrong);
    let mut wrong = original.clone();
    wrong["args"]["effects"][0]["args"]["operands"][0]["args"]["form"] =
        serde_json::json!("TheChosenColor");
    wrong["args"]["effects"][0]["args"]["operands"][0]["args"]["operands"] = serde_json::json!([]);
    cases.push(wrong);
    let mut wrong = original.clone();
    let extra = wrong["args"]["effects"][0].clone();
    wrong["args"]["effects"].as_array_mut().unwrap().push(extra);
    cases.push(wrong);
    let unbound: ir::Operation = serde_json::from_value(original.clone()).unwrap();
    assert!(lower_operation(&mut Lowering::default(), &mut Scope::default(), &unbound).is_err());
    // A player or another target domain does not become a mixed object
    // merely because the effect operand claims it is one.
    let mut wrong_domain = Scope::default();
    let target = wrong_domain.emitter.target(ValueType::Target);
    wrong_domain.bindings.bind_target(0, 0, target, false);
    assert!(lower_operation(&mut Lowering::default(), &mut wrong_domain, &unbound).is_err());
    for value in cases {
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: super::super::bindings::Resolution::Spell,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, false);
        scope.bindings.spell_or_permanent_targets.insert(target);
        assert!(lower_operation(&mut Lowering::default(), &mut scope, &operation).is_err());
    }
}

#[test]
fn mixed_target_color_choice_preserves_the_resolution_choice() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000dc13",
        "name":"Mixed Choice Probe", "layout":"normal", "mana_cost":"{0}",
        "type_line":"Instant", "oracle_text":"Target spell or permanent becomes the color of your choice until end of turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Choose {
            kind: vizier_rules::DecisionKind::Color,
            maximum: 1,
            ..
        }
    )));
    assert!(
        ability
            .continuous_programs
            .iter()
            .any(|program| program.operations.iter().any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: vizier_rules::ContributionKind::SetSourceChosenColor,
                    ..
                }
            )))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn activated_mixed_color_exact_grammar_announcement_and_literal() {
    let announcement: ir::Announcement = serde_json::from_value(serde_json::json!({
        "modes":null,"targets":[{
            "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null,"filter":{"kind":"AnyOf","args":[
                {"kind":"OnStack","args":"Spell"},
                {"kind":"InZone","args":{"Shared":"Battlefield"}}
            ]},
            "kind":{"Object":{"kind":"Any","zones":["Stack","Battlefield"]}},
            "players":null,"slot":0
        }]
    }))
    .unwrap();
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"EffectOn","args":{
            "subject":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
            "effects":[{"kind":"Term","args":{"family":"SpellOrPermanentEffect","form":"SetColor",
                "operands":[{"kind":"Term","args":{"family":"SettableColor","form":"SimpleColorList",
                    "operands":[{"kind":"Vocabulary","args":{"family":"SimpleColor","form":"White"}}]}}]}}],
            "until":"EndOfTurn"
        }
    })).unwrap();
    let mut scope = Scope {
        resolution: super::super::bindings::Resolution::Activated,
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    let mut lowering = Lowering::default();
    let targets =
        super::super::targets::lower_announcement(&mut lowering, &mut scope, &announcement, false)
            .unwrap();
    assert_eq!(targets.len(), 1);
    let target = scope.bindings.sole_target(0).unwrap();
    assert!(
        scope
            .bindings
            .spell_or_permanent_targets
            .contains(&target.register)
    );
    scope.emitter.begin_body();
    lower_operation(&mut lowering, &mut scope, &operation).unwrap();
    assert!(scope.continuous.iter().any(|program| matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(vizier_content_magic::StaticOperation::SetColorSet(mask))
            if mask == vizier_content_magic::ManaColor::White.runtime_bit()
    )));
}

#[test]
fn activated_mixed_color_compiles_as_a_color_contribution() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000dc14",
        "name":"Activated Color Probe", "layout":"normal", "mana_cost":"{1}",
        "type_line":"Creature — Human", "power":"1", "toughness":"1",
        "oracle_text":"{1}: Target spell or permanent becomes white until end of turn."
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    assert!(
        card.abilities
            .iter()
            .flat_map(|ability| &ability.continuous_programs)
            .any(|program| matches!(
                vizier_content_magic::decode_static_operation(program),
                Ok(vizier_content_magic::StaticOperation::SetColorSet(mask))
                    if mask == vizier_content_magic::ManaColor::White.runtime_bit()
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
