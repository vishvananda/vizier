//! Characteristic-defining counts apply in all zones (rules 604.3 and 208.2a).
use super::CompilePath;

#[test]
fn turn_guarded_characteristics_compile_with_opponent_count() {
    use crate::{CharacteristicCount as Count, CharacteristicExpression as Expr, EffectCondition};
    let card: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"967c2c79-7e49-448d-8d30-b2eb08b21d0a","name":"Angry Mob","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Creature","oracle_text":"Trample\nDuring your turn, Angry Mob's power and toughness are each equal to 2 plus the number of Swamps your opponents control. During turns other than yours, Angry Mob's power and toughness are each 2.","power":"2+*","toughness":"2+*","keywords":["Trample"]}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    let active = EffectCondition::SourceControllerIsActivePlayer;
    let count = Expr::Add(
        Box::new(Expr::Constant(2)),
        Box::new(Expr::Count(Count::OpponentsSwamps)),
    );
    for (ability, condition, value) in [
        (&card.abilities[0], active.clone(), count),
        (
            &card.abilities[1],
            EffectCondition::Not(Box::new(active)),
            Expr::Constant(2),
        ),
    ] {
        assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Any]);
        assert_eq!(ability.static_condition.as_ref(), Some(&condition));
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(crate::StaticOperation::DefinePowerToughness {
                power: Some(value.clone()),
                toughness: Some(value),
            })
        );
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(catalog.registries.subtypes.id_for("Swamp").is_some());
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn opponent_count_rejects_extra_and_changed_controller_predicates() {
    use oracle_ir_grammar::model::ir;
    let parse = |filters| -> ir::Expr {
        serde_json::from_value(serde_json::json!({
            "kind":"CountObjects", "args":{"kind":"Zone", "args":{
                "scope":{"Shared":"Battlefield"}, "kind":"Permanent",
                "filter":{"kind":"AllOf", "args":filters}
            }}
        }))
        .unwrap()
    };
    let subtype = serde_json::json!({"kind":"Subtype","args":"Swamp"});
    let opponents = serde_json::json!({"kind":"ControlledBy","args":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}});
    let exact = parse(vec![subtype.clone(), opponents.clone()]);
    assert_eq!(
        super::characteristic::expression(&exact),
        Some(crate::CharacteristicExpression::Count(
            crate::CharacteristicCount::OpponentsSwamps
        ))
    );
    let extra = parse(vec![
        subtype.clone(),
        opponents,
        serde_json::json!({"kind":"Tapped"}),
    ]);
    assert!(super::characteristic::expression(&extra).is_none());
    let other = parse(vec![
        subtype,
        serde_json::json!({"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"Chosen"}}}),
    ]);
    assert!(super::characteristic::expression(&other).is_none());
}

fn source(name: &str, count: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f8b1", "name":name,
        "layout":"normal", "mana_cost":"{1}", "type_line":"Creature — Human",
        "power":"*", "toughness":"*",
        "oracle_text":format!("{name}'s power and toughness are each equal to {count}."),
    }))
    .unwrap()
}

#[test]
fn node_cdas_preserve_programs_and_implicit_type_vocabulary() {
    for (name, count, semantic) in [
        (
            "Creature Probe",
            "the number of creatures you control",
            "Creature",
        ),
        ("Land Probe", "the number of lands you control", "Land"),
        (
            "Artifact Probe",
            "the number of artifacts you control",
            "Artifact",
        ),
        (
            "Enchantment Probe",
            "the number of enchantments you control",
            "Enchantment",
        ),
        ("Hand Probe", "the number of cards in your hand", "Creature"),
    ] {
        let source = source(name, count);
        let ruleset = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{name}");
        let node = result.unwrap();
        let ability = &node.abilities[0];
        assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Any]);
        assert!(ability.spec.effects.is_empty());
        assert!(matches!(
            crate::decode_static_operation(&ability.program),
            Ok(crate::StaticOperation::DefinePowerToughness { .. })
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node.clone()], &linked).unwrap();
        assert!(
            catalog.registries.card_types.id_for(semantic).is_some(),
            "{name}"
        );
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn foreign_controller_cda_is_not_conflated_with_yours() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(
        &source(
            "Foreign Probe",
            "the number of creatures your opponents control",
        ),
        &ruleset,
    );
    // The named count is for your creatures alone, so this count is one
    // value program.
    let card = result.unwrap_or_else(|error| panic!("{path:?}: {error:?}"));
    assert!(matches!(
        crate::decode_static_operation(&card.abilities[0].program),
        Ok(crate::StaticOperation::DefinePowerToughnessByValue { .. })
    ));
}

#[test]
fn graveyard_and_basic_land_counts_register_implicit_vocabulary() {
    for (name, count, card_type, subtype) in [
        (
            "Grave Creature Probe",
            "the number of creature cards in your graveyard",
            Some("Creature"),
            None,
        ),
        (
            "Grave Artifact Probe",
            "the number of artifact cards in all graveyards",
            Some("Artifact"),
            None,
        ),
        (
            "Grave Cards Probe",
            "the number of cards in all graveyards",
            None,
            None,
        ),
        (
            "Spell Grave Probe",
            "the number of instant and sorcery cards in your graveyard",
            Some("Instant"),
            None,
        ),
        (
            "Swamp Probe",
            "the number of Swamps you control",
            Some("Land"),
            Some("Swamp"),
        ),
        (
            "Forest Probe",
            "the number of Forests you control",
            Some("Land"),
            Some("Forest"),
        ),
    ] {
        let ruleset = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let source = source(name, count);
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{name}");
        let node = result.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node.clone()], &linked).unwrap();
        if let Some(card_type) = card_type {
            assert!(
                catalog.registries.card_types.id_for(card_type).is_some(),
                "{name}"
            );
        }
        if name == "Spell Grave Probe" {
            assert!(catalog.registries.card_types.id_for("Sorcery").is_some());
        }
        if let Some(subtype) = subtype {
            assert!(
                catalog.registries.subtypes.id_for(subtype).is_some(),
                "{name}"
            );
        }
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn distinct_card_types_preserve_the_offset_on_toughness() {
    use crate::{CharacteristicCount as Count, CharacteristicExpression as Expr};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f8c4", "name":"Type Probe",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Creature — Lhurgoyf",
        "power":"*", "toughness":"1+*",
        "oracle_text":"Type Probe's power is equal to the number of card types among cards in all graveyards and its toughness is equal to that number plus 1.",
    })).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    assert_eq!(
        crate::decode_static_operation(&node.abilities[0].program),
        Ok(crate::StaticOperation::DefinePowerToughness {
            power: Some(Expr::Count(Count::AllGraveyardCardTypes)),
            toughness: Some(Expr::Add(
                Box::new(Expr::Count(Count::AllGraveyardCardTypes)),
                Box::new(Expr::Constant(1))
            )),
        })
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn node_cda_count_operands_preserve_program_and_catalog_metadata() {
    use crate::{CharacteristicCount as Count, CharacteristicExpression as Expr};
    let cases = [
        (
            "Snow Probe",
            "the number of snow lands you control",
            Count::SourceControllerSnowLands,
        ),
        (
            "Wall Probe",
            "the number of non-Wall creatures you control",
            Count::SourceControllerNonWallCreatures,
        ),
        (
            "Artifact Probe",
            "1 plus the number of artifacts your opponents control",
            Count::OpponentsArtifacts,
        ),
    ];
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (name, count, expected) in cases {
        let card = source(name, count);
        let (path, result) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let artifact = result.unwrap();
        let ability = &artifact.abilities[0];
        let expected = if name == "Artifact Probe" {
            Expr::Add(Box::new(Expr::Constant(1)), Box::new(Expr::Count(expected)))
        } else {
            Expr::Count(expected)
        };
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(crate::StaticOperation::DefinePowerToughness {
                power: Some(expected.clone()),
                toughness: Some(expected),
            })
        );
        assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Any]);
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&artifact)).unwrap();
        let catalog = crate::build_catalog(vec![artifact], &linked).unwrap();
        if name == "Snow Probe" {
            assert!(catalog.registries.supertypes.id_for("Snow").is_some());
        }
        if name == "Wall Probe" {
            assert!(catalog.registries.subtypes.id_for("Wall").is_some());
        }
        assert!(
            catalog.abilities[0]
                .traits
                .contains(&crate::AbilityTrait::CharacteristicDefining)
        );
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn node_cda_count_operands_refuse_unbound_and_extra_criteria() {
    use oracle_ir_grammar::model::ir;
    let expression = |filters: serde_json::Value| -> ir::Expr {
        serde_json::from_value(serde_json::json!({"kind":"CountObjects", "args":{
            "kind":"Zone", "args": {"scope":{"Shared":"Battlefield"}, "kind":"Permanent",
                "filter":{"kind":"AllOf", "args":filters}}
        }}))
        .unwrap()
    };
    let chosen = expression(serde_json::json!([
        {"kind":"CardType", "args":"Creature"},
        {"kind":"ControlledBy", "args":{"kind":"One", "args":{"kind":"Chosen"}}}
    ]));
    assert!(super::characteristic::expression(&chosen).is_none());
    let extra = expression(serde_json::json!([
        {"kind":"CardType", "args":"Land"},
        {"kind":"Supertype", "args":"Snow"},
        {"kind":"ControlledBy", "args":{"kind":"One", "args":{"kind":"AbilityController"}}},
        {"kind":"Tapped"}
    ]));
    assert!(super::characteristic::expression(&extra).is_none());
    let wrong_name = expression(serde_json::json!([
        {"kind":"CardType", "args":"Creature"}, {"kind":"Name", "args":"Another Name"}
    ]));
    assert!(super::characteristic::expression(&wrong_name).is_none());
}

#[test]
fn node_cda_mana_colors_and_other_subtypes_keep_their_typed_counts() {
    use crate::{CharacteristicCount as Count, CharacteristicExpression as Expr, ManaColor};
    use oracle_ir_grammar::model::ir;
    let battlefield = serde_json::json!({"kind":"Zone","args":{
        "scope":{"Shared":"Battlefield"}, "kind":"Permanent",
        "filter":{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
    }});
    let graveyard = serde_json::json!({"kind":"Zone","args":{
        "scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Graveyard"}},
        "kind":"Card","filter":{"kind":"Any"}
    }});
    for (object_set, expected) in [
        (
            battlefield.clone(),
            Count::ControllerPermanentManaSymbols(ManaColor::Black),
        ),
        (
            graveyard,
            Count::ControllerGraveyardManaSymbols(ManaColor::Black),
        ),
    ] {
        let node: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"CountManaSymbols","args":{"objects":object_set,"colors":["Black"]}})).unwrap();
        assert_eq!(
            super::characteristic::expression(&node),
            Some(Expr::Count(expected))
        );
    }
    for colors in [
        vec![],
        vec!["Black", "Green"],
        vec!["Colorless"],
        vec!["Chosen"],
    ] {
        let unsupported: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"CountManaSymbols","args":{"objects":battlefield.clone(),"colors":colors}})).unwrap();
        assert!(super::characteristic::expression(&unsupported).is_none());
    }
    let colors: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"CountDistinct","args":{"objects":battlefield,"property":"Colors"}})).unwrap();
    assert_eq!(
        super::characteristic::expression(&colors),
        Some(Expr::Count(Count::SourceControllerColors))
    );
    let other: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"CountObjects","args":{"kind":"Zone","args":{
        "scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[
            {"kind":"Subtype","args":"Rat"},{"kind":"Not","args":{"kind":"SameObject","args":{"kind":"Source"}}}
        ]}
    }}})).unwrap();
    assert_eq!(
        super::characteristic::expression(&other),
        Some(Expr::OtherBattlefieldSubtype("Rat".to_owned()))
    );
}

#[test]
fn entry_life_payment_and_characteristic_compile_normal() {
    use crate::{CharacteristicCount, CharacteristicExpression, StaticOperation};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f8d1", "name":"Entry Probe",
        "layout":"normal", "mana_cost":"{3}{B}", "type_line":"Creature — Beast",
        "power":"*", "toughness":"*",
        "oracle_text":"As this creature enters, pay any amount of life. The amount you pay can't be more than the total number of white nontoken permanents your opponents control plus the total number of white cards in their graveyards.\nEntry Probe's power and toughness are each equal to the life paid as it entered."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        crate::decode_static_operation(&card.abilities[0].program),
        Ok(StaticOperation::EntersPayLifeAndStore {
            slot: 0,
            maximum: Some(CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards)
        })
    );
    assert_eq!(
        crate::decode_static_operation(&card.abilities[1].program),
        Ok(StaticOperation::DefinePowerToughness {
            power: Some(CharacteristicExpression::EntryLifePaid),
            toughness: Some(CharacteristicExpression::EntryLifePaid)
        })
    );
    assert_eq!(
        card.abilities[1].spec.active_zones,
        [crate::AbilityZone::Any]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(catalog.abilities.iter().any(|ability| {
        ability
            .traits
            .contains(&crate::AbilityTrait::CharacteristicDefining)
    }));
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn entry_life_characteristic_requires_source_and_defining_kind() {
    use oracle_ir_grammar::model::ir;
    let source: ir::Expr = serde_json::from_value(
        serde_json::json!({"kind":"EntryLifePaid","args":{"kind":"Source"}}),
    )
    .unwrap();
    let target: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"EntryLifePaid","args":{"kind":"Target","args":{"slot":0,"index":0}}})).unwrap();
    assert_eq!(
        super::characteristic::expression(&source),
        Some(crate::CharacteristicExpression::EntryLifePaid)
    );
    assert!(super::characteristic::expression(&target).is_none());
    let affected = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source));
    let changes = [ir::Change::SetBasePowerToughness {
        power: Some(source.clone()),
        toughness: Some(source),
    }];
    assert!(
        super::characteristic::lower(
            &mut super::context::Lowering::default(),
            &ir::StaticKind::Ordinary,
            &affected,
            &changes
        )
        .is_none()
    );
}

#[test]
fn named_battlefield_creatures_bind_the_printed_source() {
    use crate::{CharacteristicCount as Count, CharacteristicExpression as Expr};
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"16cf1cf9-6900-406c-a5b4-0e5750f530e0", "name":"Plague Rats",
        "layout":"normal", "mana_cost":"{2}{B}", "type_line":"Creature — Rat",
        "power":"*", "toughness":"*",
        "oracle_text":"Plague Rats's power and toughness are each equal to the number of creatures named Plague Rats on the battlefield."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let count = Expr::Count(Count::BattlefieldCreaturesNamedSource);
    assert_eq!(
        crate::decode_static_operation(&card.abilities[0].program),
        Ok(crate::StaticOperation::DefinePowerToughness {
            power: Some(count.clone()),
            toughness: Some(count)
        })
    );
    assert_eq!(
        card.abilities[0].spec.active_zones,
        [crate::AbilityZone::Any]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(
        catalog.abilities[0]
            .traits
            .contains(&crate::AbilityTrait::CharacteristicDefining)
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn crafted_colors_bind_characteristics_and_mana_to_lowered_craft() {
    use crate::{CharacteristicCount as Count, CharacteristicExpression as Expr};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"c69742bf-f0f5-4216-a602-c21f9c5a6501",
        "name":"Sunbird Standard // Sunbird Effigy", "layout":"transform",
        "keywords":["Craft","Transform","Flying","Vigilance","Haste"],
        "card_faces":[
            {"name":"Sunbird Standard","mana_cost":"{3}","type_line":"Artifact",
             "oracle_text":"{T}: Add one mana of any color.\nCraft with one or more {5} ({5}, Exile this artifact, Exile one or more other permanents you control and/or cards from your graveyard: Return this card transformed under its owner's control. Craft only as a sorcery.)"},
            {"name":"Sunbird Effigy","type_line":"Artifact Creature — Bird Construct","power":"*","toughness":"*",
             "oracle_text":"Flying, vigilance, haste\nSunbird Effigy's power and toughness are each equal to the number of colors among the exiled cards used to craft it.\n{T}: For each color among the exiled cards used to craft this creature, add one mana of that color."}
        ]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let count = Expr::Count(Count::CraftedMaterialColors);
    assert!(
        card.abilities
            .iter()
            .any(|ability| crate::decode_static_operation(&ability.program)
                == Ok(crate::StaticOperation::DefinePowerToughness {
                    power: Some(count.clone()),
                    toughness: Some(count.clone())
                }))
    );
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.program == vizier_content_magic::craft::colors_mana())
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn shapeshifter_stored_number_compiles_normal() {
    use crate::{CharacteristicExpression as Expr, StaticOperation, StoredIntegerChoice};
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"82a6d89d-9215-4540-b7d5-26cdd6afb05b","name":"Shapeshifter","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"As this creature enters, choose a number between 0 and 7.\nAt the beginning of your upkeep, you may choose a number between 0 and 7.\nShapeshifter's power is equal to the last chosen number and its toughness is equal to 7 minus that number.","power":"*","toughness":"7-*"}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let choice = StoredIntegerChoice {
        slot: 0,
        minimum: 0,
        maximum: 7,
        optional: false,
    };
    assert!(
        card.abilities
            .iter()
            .any(|a| crate::decode_entry_stored_integer(&a.program) == Ok(Some(choice)))
    );
    let trigger = card
        .abilities
        .iter()
        .find(|a| {
            crate::decode_object_stored_integer(&a.program)
                == Ok(Some(StoredIntegerChoice {
                    optional: true,
                    ..choice
                }))
        })
        .unwrap();
    assert!(!trigger.trigger_optional);
    assert_eq!(
        trigger.spec.trigger.as_ref().unwrap().controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    let chosen = Expr::StoredInteger {
        slot: 0,
        default: 0,
    };
    assert!(
        card.abilities
            .iter()
            .any(|a| a.spec.active_zones == [crate::AbilityZone::Any]
                && crate::decode_static_operation(&a.program)
                    == Ok(StaticOperation::DefinePowerToughness {
                        power: Some(chosen.clone()),
                        toughness: Some(Expr::Subtract(
                            Box::new(Expr::Constant(7)),
                            Box::new(chosen.clone())
                        ))
                    }))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn combat_forest_definition_compiles_both_clauses() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"8d134a60-e1e5-4163-8bdc-36af91567185","name":"Gaea's Liege","layout":"normal","mana_cost":"{3}{G}{G}{G}","type_line":"Creature — Avatar","oracle_text":"As long as Gaea's Liege isn't attacking, its power and toughness are each equal to the number of Forests you control. As long as Gaea's Liege is attacking, its power and toughness are each equal to the number of Forests defending player controls.\n{T}: Target land becomes a Forest until this creature leaves the battlefield.","power":"*","toughness":"*"}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    let value = crate::CharacteristicExpression::Count(
        crate::CharacteristicCount::SourceControllerOrAttackingDefenderForests,
    );
    assert_eq!(
        crate::decode_static_operation(&card.abilities[0].program),
        Ok(crate::StaticOperation::DefinePowerToughness {
            power: Some(value.clone()),
            toughness: Some(value)
        })
    );
    assert_eq!(
        card.abilities[0].spec.active_zones,
        [crate::AbilityZone::Any]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(catalog.registries.subtypes.id_for("Forest").is_some());
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn combat_forest_operands_reject_changed_counts_and_guards() {
    use super::conditional_stats::{CombatRole, ForestOwner, combat_role, forest_count};
    use oracle_ir_grammar::model::ir;
    let count = |player| -> ir::Expr {
        serde_json::from_value(serde_json::json!({"kind":"CountObjects","args":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[{"kind":"Subtype","args":"Forest"},{"kind":"ControlledBy","args":{"kind":"One","args":player}}]}}}})).unwrap()
    };
    assert_eq!(
        forest_count(&count(serde_json::json!({"kind":"AbilityController"}))),
        Some(ForestOwner::Controller)
    );
    assert_eq!(
        forest_count(&count(
            serde_json::json!({"kind":"DefendingPlayerOf","args":{"kind":"Source"}})
        )),
        Some(ForestOwner::Defender)
    );
    assert_eq!(
        forest_count(&count(serde_json::json!({"kind":"Chosen"}))),
        None
    );
    let guard: ir::Condition = serde_json::from_value(serde_json::json!({"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"Not","args":{"kind":"Attacking"}}}})).unwrap();
    assert_eq!(combat_role(&guard), Some(CombatRole::NotAttacking));
    let other: ir::Condition = serde_json::from_value(serde_json::json!({"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"Tapped"}}})).unwrap();
    assert_eq!(combat_role(&other), None);
}

#[test]
fn combat_forest_pair_requires_both_complete_complementary_branches() {
    use super::conditional_stats::{CombatRole, ForestDefinition, ForestOwner, forest_pair};
    let idle = ForestDefinition {
        role: CombatRole::NotAttacking,
        power: ForestOwner::Controller,
        toughness: ForestOwner::Controller,
    };
    let attack = ForestDefinition {
        role: CombatRole::Attacking,
        power: ForestOwner::Defender,
        toughness: ForestOwner::Defender,
    };
    assert_eq!(forest_pair(&[(0, idle), (1, attack)]), Some((0, 1)));
    assert_eq!(forest_pair(&[(0, idle)]), None);
    assert_eq!(forest_pair(&[(0, idle), (1, idle)]), None);
    assert_eq!(
        forest_pair(&[
            (0, idle),
            (
                1,
                ForestDefinition {
                    toughness: ForestOwner::Controller,
                    ..attack
                }
            )
        ]),
        None
    );
    assert_eq!(forest_pair(&[(0, idle), (1, attack), (2, attack)]), None);
}
