#[test]
fn lich_lowered_programs_preserve_life_and_sacrifice_receipts() {
    use super::CompilePath;
    use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"5b7515f2-7a5a-4e2a-9784-6cbacd768172", "name":"Lich",
        "layout":"normal", "mana_cost":"{B}{B}{B}{B}", "type_line":"Enchantment",
        "oracle_text":"As this enchantment enters, you lose life equal to your life total.\nYou don't lose the game for having 0 or less life.\nIf you would gain life, draw that many cards instead.\nWhenever you're dealt damage, sacrifice that many nontoken permanents. If you can't, you lose the game.\nWhen this enchantment is put into a graveyard from the battlefield, you lose the game."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [entry, survival, replacement, sacrifice, departure] = card.abilities.as_slice() else {
        panic!("five Lich abilities");
    };
    assert!(entry.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::PlayerLifeTotal,
            ..
        }
    )));
    assert!(entry.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            ..
        }
    )));
    assert_eq!(
        crate::decode_static_restriction(&survival.program),
        Ok(crate::StaticRestriction::CantLoseForLifeTotal)
    );
    assert_eq!(
        crate::decode_static_restriction(&replacement.program),
        Ok(crate::StaticRestriction::ReplaceLifeGainWithDraw)
    );
    assert_eq!(
        sacrifice.program,
        crate::compiler_effects::sacrifice_objects_or_lose_program()
    );
    assert!(departure.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::LoseGame,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn lich_receipt_requires_matching_sacrifice_and_damage_amount() {
    use oracle_ir_grammar::model::ir;
    let cases = [
        serde_json::json!({"kind":"If","args":{"condition":{"kind":"Compare","args":{"left":{"kind":"CountObjects","args":{"kind":"Transition","args":{"phase":"Before","result":1}}},"test":{"kind":"Compare","args":{"comparison":"Less","value":{"kind":"EventAmount"}}}}},"then":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Keyword","args":{"action":"LoseGame","actor":{"kind":"One","args":{"kind":"AbilityController"}}}}}}]},"otherwise":{"instructions":[]}}}),
        serde_json::json!({"kind":"If","args":{"condition":{"kind":"Compare","args":{"left":{"kind":"CountObjects","args":{"kind":"Transition","args":{"phase":"After","result":0}}},"test":{"kind":"Compare","args":{"comparison":"Less","value":{"kind":"EventAmount"}}}}},"then":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Keyword","args":{"action":"LoseGame","actor":{"kind":"One","args":{"kind":"AbilityController"}}}}}}]},"otherwise":{"instructions":[]}}}),
    ];
    for value in cases {
        let instruction: ir::Instruction = serde_json::from_value(value).unwrap();
        let mut scope = super::bindings::Scope {
            damage_sacrifice: Some(0),
            final_step: true,
            ..Default::default()
        };
        let (_, result) = super::flow::lower_at(
            &mut super::context::Lowering::default(),
            &mut scope,
            &[instruction],
            0,
        );
        assert!(result.is_err());
    }
}
