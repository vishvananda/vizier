use crate::CardSource;

#[test]
fn entry_exile_receipts_compile_and_admit() {
    use super::CompilePath;
    use vizier_content_magic::{CounterKind, StaticOperation};
    let source: CardSource = serde_json::from_str(r#"{"oracle_id":"100218ce-1572-4bce-bb00-d2df5f68705c","name":"Frankenstein's Monster","layout":"normal","mana_cost":"{X}{B}{B}","type_line":"Creature — Zombie","oracle_text":"As this creature enters, exile X creature cards from your graveyard. If you can't, put this creature into its owner's graveyard instead of onto the battlefield. For each creature card exiled this way, this creature enters with a +2/+0, +1/+1, or +0/+2 counter on it.","power":"0","toughness":"1"}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let expected = StaticOperation::EntersExilesCreatureCardsWithVariableCounters {
        counters: vec![
            CounterKind::PlusTwoPlusZero,
            CounterKind::PlusOnePlusOne,
            CounterKind::PlusZeroPlusTwo,
        ],
    };
    assert_eq!(
        crate::decode_static_operation(&card.abilities[0].program),
        Ok(expected.clone())
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .program(catalog.abilities[0].programs.replacement.unwrap())
        .unwrap();
    assert_eq!(crate::decode_static_operation(program), Ok(expected));
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .unwrap();
    assert_eq!(rendered, source.oracle_text.unwrap());
}

#[test]
fn entry_exile_receipts_refuse_changed_operands() {
    use oracle_ir_grammar::model::ir;
    let original: serde_json::Value = serde_json::from_str(r#"{"args":{"active":"SourceEntering","body":{"instructions":[{"args":{"operation":{"args":{"constraints":[],"count":{"AsManyAsCan":{"args":{"kind":"Source"},"kind":"CastX"}},"objects":{"args":{"filter":{"args":"Creature","kind":"CardType"},"kind":"Card","scope":{"Players":{"players":{"args":{"kind":"AbilityController"},"kind":"One"},"zone":"Graveyard"}}},"kind":"Zone"},"player":{"kind":"AbilityController"}},"kind":"ChooseObjects"},"result":0},"kind":"Effect"},{"args":{"operation":{"args":{"destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},"objects":{"args":0,"kind":"Selected"},"qualifiers":[]},"kind":"Move"},"result":1},"kind":"Effect"},{"args":{"condition":{"args":{"left":{"args":{"args":{"filter":{"args":{"Shared":"Exile"},"kind":"InZone"},"objects":{"args":{"phase":"After","result":1},"kind":"Transition"}},"kind":"Matching"},"kind":"CountObjects"},"test":{"args":{"comparison":"Equal","value":{"args":{"kind":"Source"},"kind":"CastX"}},"kind":"Compare"}},"kind":"Compare"},"otherwise":{"instructions":[{"args":{"operation":{"args":{"change":{"SetDestination":"OwnersGraveyard"}},"kind":"ModifyEvent"},"result":4294967294},"kind":"Effect"}]},"then":{"instructions":[{"args":{"operation":{"args":{"change":{"Entry":{"CountersOfChoice":{"amount":{"args":{"args":{"filter":{"args":[{"args":"Creature","kind":"CardType"},{"args":{"Shared":"Exile"},"kind":"InZone"}],"kind":"AllOf"},"objects":{"args":{"phase":"After","result":1},"kind":"Transition"}},"kind":"Matching"},"kind":"CountObjects"},"distinct":false,"kinds":[{"PowerToughness":[2,0]},{"PowerToughness":[1,1]},{"PowerToughness":[0,2]}]}}}},"kind":"ModifyEvent"},"result":4294967295},"kind":"Effect"}]}},"kind":"If"}]},"event":{"Enter":{"objects":{"args":{"kind":"Source"},"kind":"SameObject"}}}},"kind":"Replacement"}"#).unwrap();
    for edit in 0..8 {
        let mut ast = original.clone();
        let instructions = &mut ast["args"]["body"]["instructions"];
        if edit == 0 {
            instructions[0]["args"]["operation"]["args"]["objects"]["args"]["scope"]["Players"]["zone"] =
                "Hand".into();
        }
        if edit == 1 {
            instructions[1]["args"]["operation"]["args"]["objects"]["args"] = 8.into();
        }
        if edit == 2 {
            instructions[2]["args"]["condition"]["args"]["left"]["args"]["args"]["objects"]["args"]
                ["result"] = 8.into();
        }
        if edit == 3 {
            instructions[2]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]["change"]
                ["Entry"]["CountersOfChoice"]["amount"]["args"]["args"]["objects"]["args"]["result"] =
                8.into();
        }
        if edit == 4 {
            instructions[1]["args"]["operation"]["args"]["destination"]["Exile"]["visibility"] =
                "FaceDown".into();
        }
        if edit == 5 {
            instructions[2]["args"]["otherwise"]["instructions"][0]["args"]["operation"]["args"]
                ["change"]["SetDestination"] = "Exile".into();
        }
        if edit == 6 {
            instructions[2]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]["change"]
                ["Entry"]["CountersOfChoice"]["distinct"] = true.into();
        }
        if edit == 7 {
            instructions[2]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]["change"]
                ["Entry"]["CountersOfChoice"]["kinds"].as_array_mut().unwrap().pop();
        }
        let ability: ir::Ability = serde_json::from_value(ast).unwrap();
        assert!(
            super::replacement::lower_replacement(
                &mut super::context::Lowering::default(),
                &ability
            )
            .is_err(),
            "edit {edit}"
        );
    }
}

#[test]
fn entry_color_and_opponent_choices_preserve_order_and_chooser() {
    use super::frame::NodeAbility;
    use oracle_ir_grammar::model::ir;
    let original: serde_json::Value = serde_json::from_str(r#"{"args":{"active":"SourceEntering","body":{"instructions":[{"args":{"operation":{"args":{"choosers":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"Color","terms":{"count":{"Exactly":{"args":1,"kind":"Constant"}},"except":[],"options":[{"args":{"family":"ChoosableColor","form":"AnyColor","operands":[]},"kind":"Term"}],"ordered":false,"random":false,"secret":false,"unchosen":false}},"kind":"ChooseValue"},"result":4294967295},"kind":"Effect"},{"args":{"operation":{"args":{"choosers":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"Player","terms":{"count":{"Exactly":{"args":1,"kind":"Constant"}},"except":[],"options":[{"args":{"args":{"kind":"AbilityController"},"kind":"OpponentsOf"},"kind":"Players"}],"ordered":false,"random":false,"secret":false,"unchosen":false}},"kind":"ChooseValue"},"result":4294967294},"kind":"Effect"}]},"event":{"Enter":{"objects":{"args":{"kind":"Source"},"kind":"SameObject"}}}},"kind":"Replacement"}"#).unwrap();
    let ability: ir::Ability = serde_json::from_value(original.clone()).unwrap();
    let result =
        super::replacement::lower_replacement(&mut super::context::Lowering::default(), &ability)
            .unwrap();
    let NodeAbility::Replacement(replacement) = result else {
        panic!("entry replacement");
    };
    assert_eq!(
        crate::decode_static_operation(&replacement.program),
        Ok(crate::StaticOperation::EntersChooseValues {
            choices: vec![
                crate::EntryValueKind::Color,
                crate::EntryValueKind::Opponent
            ]
        })
    );
    let mut changed = original;
    changed["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["choosers"]["args"]["kind"] =
        "Chosen".into();
    let ability: ir::Ability = serde_json::from_value(changed).unwrap();
    assert!(
        super::replacement::lower_replacement(&mut super::context::Lowering::default(), &ability)
            .is_err()
    );
}

#[test]
fn multi_domain_entry_binds_unique_basic_land_choice() {
    use super::replacement::{EntryChoice, entry_value};
    use oracle_ir_grammar::model::ir;
    let mut ast: serde_json::Value = serde_json::from_str(r#"{"args":{"active":"SourceEntering","body":{"instructions":[{"args":{"operation":{"args":{"choosers":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"BasicLandType","terms":{"count":{"Exactly":{"args":1,"kind":"Constant"}},"except":[],"options":[],"ordered":false,"random":false,"secret":false,"unchosen":false}},"kind":"ChooseValue"},"result":4294967295},"kind":"Effect"},{"args":{"operation":{"args":{"choosers":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"Color","terms":{"count":{"Exactly":{"args":1,"kind":"Constant"}},"except":[],"options":[{"args":{"family":"ChoosableColor","form":"AnyColor","operands":[]},"kind":"Term"}],"ordered":false,"random":false,"secret":false,"unchosen":false}},"kind":"ChooseValue"},"result":4294967294},"kind":"Effect"},{"args":{"operation":{"args":{"choosers":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"Player","terms":{"count":{"Exactly":{"args":1,"kind":"Constant"}},"except":[],"options":[{"args":{"args":{"kind":"AbilityController"},"kind":"OpponentsOf"},"kind":"Players"}],"ordered":false,"random":false,"secret":false,"unchosen":false}},"kind":"ChooseValue"},"result":4294967293},"kind":"Effect"}]},"event":{"Enter":{"objects":{"args":{"kind":"Source"},"kind":"SameObject"}}}},"kind":"Replacement"}"#).unwrap();
    let binding = |value: &serde_json::Value| {
        let ability: ir::Ability = serde_json::from_value(value.clone()).unwrap();
        entry_value(&[ability])
    };
    assert_eq!(
        binding(&ast),
        Some(EntryChoice::Single(crate::EntryValueKind::BasicLandType))
    );
    let original = ast.clone();
    ast["args"]["body"]["instructions"]
        .as_array_mut()
        .unwrap()
        .swap(0, 2);
    assert_eq!(
        binding(&ast),
        Some(EntryChoice::Single(crate::EntryValueKind::BasicLandType))
    );
    for edit in 0..4 {
        let mut changed = original.clone();
        let instructions = &mut changed["args"]["body"]["instructions"];
        match edit {
            0 => instructions[0]["args"]["operation"]["args"]["terms"]["secret"] = true.into(),
            1 => {
                instructions[0]["args"]["operation"]["args"]["terms"]["count"]["Exactly"]["args"] =
                    2.into();
            }
            2 => instructions[2] = instructions[0].clone(),
            3 => {
                instructions[2]["args"]["operation"]["args"]["terms"]["options"][0]["args"]["args"]
                    ["kind"] = "Chosen".into();
            }
            _ => unreachable!(),
        }
        assert_eq!(binding(&changed), None, "edit {edit}");
    }
    let mut pair = original.clone();
    let instructions = pair["args"]["body"]["instructions"].as_array_mut().unwrap();
    instructions.truncate(2);
    instructions[0]["args"]["operation"]["args"]["kind"] = "CreatureType".into();
    assert_eq!(binding(&pair), Some(EntryChoice::CreatureTypeAndColor));
    let mut first = pair.clone();
    first["args"]["body"]["instructions"]
        .as_array_mut()
        .unwrap()
        .truncate(1);
    let mut second = pair.clone();
    second["args"]["body"]["instructions"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let first: ir::Ability = serde_json::from_value(first).unwrap();
    let second: ir::Ability = serde_json::from_value(second).unwrap();
    assert_eq!(
        entry_value(&[first.clone(), second.clone()]),
        Some(EntryChoice::CreatureTypeAndColor)
    );
    assert_eq!(
        entry_value(&[second, first.clone()]),
        Some(EntryChoice::CreatureTypeAndColor)
    );
    assert_eq!(entry_value(&[first.clone(), first]), None);
    pair["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["terms"]["secret"] =
        true.into();
    assert_eq!(binding(&pair), None);
    let ability: ir::Ability = serde_json::from_value(original).unwrap();
    assert_eq!(entry_value(&[ability.clone(), ability]), None);
}

#[test]
fn multi_choice_aura_keeps_entry_receipt_and_controlled_land_target() {
    use super::CompilePath;
    let source: CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-000000000963","name":"Entry Prism","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant land you control\nAs this Aura enters, choose a basic land type, a color, and an opponent.\nEnchanted land is the chosen type.","keywords":["Enchant"]}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [target] = card.abilities[0].spec.targets.as_slice() else {
        panic!("one enchant target")
    };
    let crate::TargetSpecPredicate::ObjectMatching {
        domain,
        predicate,
        inputs,
    } = &target.predicate
    else {
        panic!("controlled land predicate")
    };
    assert_eq!(*domain, vizier_content_magic::TargetObjectDomain::Permanent);
    assert_eq!(inputs, &[crate::TargetSpecPredicateInput::Controller]);
    let vizier_rules::ObjectPredicate::All(parts) = predicate else {
        panic!("land and controller conjunction")
    };
    assert_eq!(parts.len(), 2);
    assert!(parts.contains(&vizier_rules::ObjectPredicate::CardTypes(
        crate::PermanentType::Land.runtime_bit()
    )));
    assert!(parts.contains(&vizier_rules::ObjectPredicate::ControlledBy(0)));
    assert_eq!(
        crate::decode_static_operation(&card.abilities[1].program),
        Ok(crate::StaticOperation::EntersChooseValues {
            choices: vec![
                crate::EntryValueKind::BasicLandType,
                crate::EntryValueKind::Color,
                crate::EntryValueKind::Opponent
            ]
        })
    );
    assert_eq!(
        crate::decode_static_operation(&card.abilities[2].program),
        Ok(crate::StaticOperation::SetAttachedChosenBasicLandType)
    );
    let selector = card.abilities[2].static_selector.as_ref().unwrap();
    assert!(selector.attached_to_source());
    assert_eq!(selector.permanent_types, [crate::PermanentType::Land]);
    let mut altered = card.clone();
    let vizier_rules::Operation::ConstEntryValueDomain { value, .. } =
        &mut altered.abilities[1].program.operations[0]
    else {
        panic!("entry choice domain")
    };
    *value = crate::EntryValueKind::CardType;
    assert!(
        crate::compile_catalog(
            &rules,
            vec![altered],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete
        )
        .is_err()
    );
    crate::compile_catalog(
        &rules,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
}
