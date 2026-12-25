//! One locked object loses one ordinary keyword through cleanup (rules 611.2c, 613.1f).
use crate::oracle_node::CompilePath;

#[test]
fn source_keyword_loss_requires_a_battlefield_ability() {
    let mut lowering = super::Lowering::default();
    let mut scope = super::Scope {
        resolution: super::Resolution::Activated,
        ..super::Scope::default()
    };
    assert!(super::fixed_loss_source(&lowering, &scope));
    lowering.zones = Some(vec![crate::AbilityZone::Battlefield]);
    assert!(super::fixed_loss_source(&lowering, &scope));
    lowering.zones = Some(vec![crate::AbilityZone::Hand]);
    assert!(!super::fixed_loss_source(&lowering, &scope));
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(!super::fixed_loss_source(&lowering, &scope));
    lowering.zones = None;
    scope.resolution = super::Resolution::Triggered;
    assert!(super::fixed_loss_source(&lowering, &scope));
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(!super::fixed_loss_source(&lowering, &scope));
    lowering.zones = None;
    scope.resolution = super::Resolution::Spell;
    assert!(!super::fixed_loss_source(&lowering, &scope));
}

#[test]
fn triggered_indefinite_keyword_loss_keeps_source_and_duration() {
    use vizier_rules::{ActionKind, DurationKind, Operation, ValueType};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "5948381a-419d-4b8b-8ea2-ea623cb0d606",
        "name": "Elder Land Wurm", "layout": "normal", "mana_cost": "{4}{W}{W}{W}",
        "type_line": "Creature — Dragon Wurm", "power": "5", "toughness": "5",
        "keywords": ["Defender", "Trample"],
        "oracle_text": "Defender, trample\nWhen this creature blocks, it loses defender."
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| !ability.continuous_programs.is_empty())
        .unwrap();
    assert!(
        ability
            .referenced_keywords()
            .any(|keyword| keyword == crate::GrantedKeyword::Defender)
    );
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]),
        Ok(vizier_content_magic::StaticOperation::RemoveCapturedKeywordFromTarget { .. })
    ));
    assert!(
        ability
            .program
            .parameters
            .iter()
            .any(|parameter| parameter.value_type == ValueType::Object
                || parameter.value_type == ValueType::Target)
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::Permanent,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn indefinite_keyword_loss_requires_a_snapshot_permanent_subject() {
    use oracle_ir_grammar::model::ir;
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateContinuousEffect", "args": {
            "source":{"kind":"Source"},
            "affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
            "changes":[{"kind":"LosesAbility","args":{"kind":"Term","args":{"family":"CheckHasable","form":"Defender","operands":[]}}}],
            "duration":"Indefinite", "evaluation":"Snapshot"
        }
    })).unwrap();
    let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = &operation
    else {
        panic!("continuous effect")
    };
    let mut lowering = super::Lowering::default();
    let scope = super::Scope {
        resolution: super::Resolution::Triggered,
        ..super::Scope::default()
    };
    let effect = super::Effect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    };
    assert!(super::check_keyword_loss(&mut lowering, &scope, &operation, &effect).is_ok());
    let live = ir::EffectEvaluation::LiveObjects;
    let live_effect = super::Effect {
        evaluation: &live,
        ..effect
    };
    assert!(super::check_keyword_loss(&mut lowering, &scope, &operation, &live_effect).is_err());
}

#[test]
fn removed_keyword_requires_a_known_unparameterized_leaf() {
    use super::super::keyword;
    use super::Lowering;
    use oracle_ir_grammar::model::ir;
    let term = |family: &str, form: &str, operands: Vec<ir::Operand>| ir::Operand::Term {
        family: family.to_owned(),
        form: form.to_owned(),
        operands,
    };
    for (form, expected) in [
        ("Flying", crate::GrantedKeyword::Flying),
        ("Defender", crate::GrantedKeyword::Defender),
        ("Trample", crate::GrantedKeyword::Trample),
        ("Banding", crate::GrantedKeyword::Banding),
        ("Flanking", crate::GrantedKeyword::Flanking),
    ] {
        assert_eq!(
            keyword::removed(
                &mut Lowering::default(),
                &term("CheckHasable", form, vec![])
            )
            .unwrap(),
            expected
        );
    }
    assert_eq!(
        keyword::removed_set(
            &mut Lowering::default(),
            &term("CheckHasable", "AnyBandsWithOthers", vec![])
        )
        .unwrap(),
        vec![
            crate::GrantedKeyword::BandsWithOther,
            crate::GrantedKeyword::BandsWithOtherLegendary
        ]
    );
    assert_eq!(
        keyword::removed_set(
            &mut Lowering::default(),
            &term("CheckHasable", "AnyLandwalk", vec![])
        )
        .unwrap(),
        vec![crate::GrantedKeyword::Landwalk]
    );
    for operand in [
        term("OtherFamily", "Flying", vec![]),
        term("CheckHasable", "Flying", vec![ir::Operand::Bool(true)]),
        term(
            "CheckHasable",
            "AnyBandsWithOthers",
            vec![ir::Operand::Bool(true)],
        ),
        term("CheckHasable", "Protection", vec![]),
        term("CheckHasable", "NotAKeyword", vec![]),
        ir::Operand::Text("Flying".to_owned()),
    ] {
        assert!(keyword::removed_set(&mut Lowering::default(), &operand).is_err());
    }
}

#[test]
fn landwalk_loss_reads_the_battlefield_land_quality() {
    use oracle_ir_grammar::model::{ir, mtg_types::SubType};
    let operand = |scope, filter| ir::Operand::Term {
        family: "CheckHasable".into(),
        form: "Landwalk".into(),
        operands: vec![ir::Operand::Objects(ir::ObjectSet::Zone {
            scope,
            kind: ir::ObjectKind::Permanent,
            filter,
        })],
    };
    let battlefield = ir::ZoneScope::Shared(ir::EventZone::Battlefield);
    assert_eq!(
        super::super::keyword::removed(
            &mut super::Lowering::default(),
            &operand(battlefield, ir::ObjectFilter::Subtype(SubType::Forest))
        )
        .unwrap(),
        crate::GrantedKeyword::Forestwalk
    );
    for invalid in [
        operand(
            ir::ZoneScope::Shared(ir::EventZone::Graveyard),
            ir::ObjectFilter::Subtype(SubType::Forest),
        ),
        operand(
            ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            ir::ObjectFilter::Any,
        ),
        operand(
            ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            ir::ObjectFilter::Subtype(SubType::Desert),
        ),
    ] {
        assert!(super::super::keyword::removed(&mut super::Lowering::default(), &invalid).is_err());
    }
}

#[test]
fn forestwalk_loss_compiles_through_normal_catalog_path() {
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "2b483041-4dea-468a-9857-50dae2e8a57d",
        "name": "Scarwood Hag", "layout": "normal", "mana_cost": "{1}{G}",
        "type_line": "Creature — Hag", "power": "1", "toughness": "1",
        "oracle_text": "{G}{G}{G}{G}, {T}: Target creature gains forestwalk until end of turn. (It can't be blocked as long as defending player controls a Forest.)\n{T}: Target creature loses forestwalk until end of turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[1];
    assert!(
        ability
            .referenced_keywords()
            .any(|k| k == crate::GrantedKeyword::Forestwalk)
    );
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]),
        Ok(vizier_content_magic::StaticOperation::RemoveCapturedKeywordFromTarget { .. })
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn pump_and_keyword_loss_share_the_next_turn_deadline() {
    use vizier_rules::{DurationKind, DurationPlayer, Operation};
    let card = source(
        "Instant",
        "Target creature gets -2/-0 and loses flying until your next turn.",
        &[],
    );
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.continuous_programs.len(), 2);
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstDuration {
            value: DurationKind::UntilNextTurn {
                player: DurationPlayer::EffectController
            },
            ..
        }
    )));
    assert!(ability.continuous_programs.iter().any(|program| matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(vizier_content_magic::StaticOperation::RemoveCapturedKeywordFromTarget { .. })
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn source(type_line: &str, text: &str, keywords: &[&str]) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cb75",
        "name": "Keyword Loss Probe", "layout": "normal", "mana_cost": "{0}",
        "type_line": type_line, "power": "1", "toughness": "4",
        "oracle_text": text, "keywords": keywords,
    }))
    .unwrap()
}

#[test]
fn one_fixed_object_loses_one_keyword_until_cleanup() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, text, keywords, expected) in [
        (
            "Instant",
            "Target creature loses flying until end of turn.",
            &[][..],
            crate::GrantedKeyword::Flying,
        ),
        (
            "Creature",
            "Defender\n{4}: This creature loses defender until end of turn.",
            &["Defender"][..],
            crate::GrantedKeyword::Defender,
        ),
    ] {
        let card = source(kind, text, keywords);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let node = result.unwrap();
        assert_eq!(node.card.keywords, keywords);
        let ability = node
            .abilities
            .iter()
            .find(|ability| !ability.continuous_programs.is_empty())
            .unwrap();
        assert!(
            ability
                .referenced_keywords()
                .any(|keyword| keyword == expected)
        );
        assert!(matches!(
            vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]),
            Ok(vizier_content_magic::StaticOperation::RemoveCapturedKeywordFromTarget { .. })
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        assert!(
            catalog
                .registries
                .keywords
                .id_for(expected.oracle_name())
                .is_some()
        );
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn keyword_loss_refuses_durations_and_parameterized_abilities() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Target creature loses hexproof from red until end of turn.",
        "Target creature spell loses flying until end of turn.",
    ] {
        let card = source("Instant", text, &[]);
        let (_, result) = compiler.compile_with_path(&card, &rules);
        assert!(result.is_err(), "{text}");
    }
}

#[test]
fn battlefield_set_loses_a_keyword_at_resolution() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(
        "Instant",
        "All creatures lose flying until end of turn.",
        &[],
    );
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(
        ability
            .referenced_keywords()
            .any(|k| k == crate::GrantedKeyword::Flying)
    );
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]),
        Ok(vizier_content_magic::StaticOperation::RemoveCapturedKeywordFromTarget { .. })
    ));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::ForEach { operations, .. }
        if operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::CreateContinuousEffect, .. }))
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn grouped_keyword_losses_emit_every_contribution() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "9879a4f3-3b9c-45cf-af03-7f2ae4c689b4",
        "name": "Tolaria", "layout": "normal", "type_line": "Legendary Land",
        "oracle_text": "{T}: Add {U}.\n{T}: Target creature loses banding and all \"bands with other\" abilities until end of turn. Activate only during any upkeep step."
    })).unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|a| a.continuous_programs.len() == 3)
        .unwrap();
    for keyword in [
        crate::GrantedKeyword::Banding,
        crate::GrantedKeyword::BandsWithOther,
        crate::GrantedKeyword::BandsWithOtherLegendary,
    ] {
        assert!(
            ability
                .referenced_keywords()
                .any(|actual| actual == keyword)
        );
    }
    for program in &ability.continuous_programs {
        assert!(matches!(
            vizier_content_magic::decode_static_operation(program),
            Ok(vizier_content_magic::StaticOperation::RemoveCapturedKeywordFromTarget { .. })
        ));
    }
    let captures: Vec<_> = ability
        .continuous_programs
        .iter()
        .map(|program| {
            program
                .captures
                .iter()
                .map(|capture| capture.tag)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(captures, [vec![0, 1], vec![0, 2], vec![0, 3]]);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
