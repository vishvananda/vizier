use super::{CompilePath, NodeAbility};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{PermanentType, StaticRestriction};

#[test]
fn battlefield_entry_restrictions_compile_and_admit() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, expected) in [
        (
            "Permanents enter tapped.",
            StaticRestriction::PermanentsEnterTapped,
        ),
        (
            "Artifacts and lands enter tapped.",
            StaticRestriction::PermanentTypesEnterTapped {
                permanent_types: vec![PermanentType::Artifact, PermanentType::Land],
            },
        ),
        (
            "Creatures your opponents control enter tapped.",
            StaticRestriction::OpponentsPermanentTypesEnterTapped {
                permanent_types: vec![PermanentType::Creature],
            },
        ),
        (
            "Artifacts, creatures, and lands your opponents control enter tapped.",
            StaticRestriction::OpponentsPermanentTypesEnterTapped {
                permanent_types: vec![
                    PermanentType::Artifact,
                    PermanentType::Creature,
                    PermanentType::Land,
                ],
            },
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f910", "name":"Entry Rule Probe",
            "layout":"normal", "mana_cost":"{3}", "type_line":"Enchantment", "oracle_text":text, "keywords":[]
        })).unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(
            crate::decode_static_restriction(&ability.program),
            Ok(expected),
            "{text}"
        );
        assert_eq!(ability.mechanic_id, "oracle.static");
        assert!(ability.display.is_some());
        assert!(ability.spec.effects.is_empty());
        let admitted = crate::compile_catalog(
            &rules,
            vec![card.clone()],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
        assert_eq!(admitted.catalog.abilities[0].programs.continuous.len(), 1);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn battlefield_entry_predicates_and_changes_refuse_unrepresentable_operands() {
    let original = serde_json::json!({"kind":"Replacement","args":{
        "active":"Battlefield", "event":{"Enter":{"objects":{"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"ControlledBy","args":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}}
        ]}}}, "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"SetTapped":true}}},"result":u32::MAX}}]}
    }});
    let valid: ir::Ability = serde_json::from_value(original.clone()).unwrap();
    assert!(matches!(
        super::lower(0, &valid, std::slice::from_ref(&valid)),
        Ok(NodeAbility::Static(_))
    ));
    for edit in 0..6 {
        let mut value = original.clone();
        if edit == 0 {
            value["args"]["event"]["Enter"]["objects"]["args"][1]["args"] =
                serde_json::json!({"kind":"One","args":{"kind":"AbilityController"}});
        } else if edit == 1 {
            value["args"]["event"]["Enter"]["objects"]["args"][1]["args"]["args"] =
                serde_json::json!({"kind":"Active"});
        } else if edit == 2 {
            // A color is not a word of the type line (rule 614.12).
            value["args"]["event"]["Enter"]["objects"]["args"][0] =
                serde_json::json!({"kind":"Colorless"});
        } else if edit == 3 {
            value["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["SetTapped"] =
                false.into();
        } else if edit == 4 {
            value["args"]["event"]["Enter"]["objects"]["args"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"kind":"Token"}));
        } else {
            value["args"]["body"]["instructions"]
                .as_array_mut()
                .unwrap()
                .push(original["args"]["body"]["instructions"][0].clone());
        }
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        assert!(
            super::lower(0, &ability, std::slice::from_ref(&ability)).is_err(),
            "edit {edit}"
        );
    }
}

/// The closed restrictions hold only permanent types. Any other card type is
/// tested on each entering object by the predicate prohibition, and no
/// permanent has the instant type (rules 304.4 and 614.12).
#[test]
fn a_card_type_outside_the_closed_entry_rules_stays_in_the_predicate() {
    use vizier_rules::{ObjectPredicate, Operation, ProgramKind, ProhibitedAct};
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Replacement","args":{
            "active":"Battlefield", "event":{"Enter":{"objects":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Instant"},
                {"kind":"ControlledBy","args":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}}
            ]}}}, "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"SetTapped":true}}},"result":u32::MAX}}]}
        }
    }))
    .unwrap();
    let Ok(NodeAbility::Static(rule)) = super::lower(0, &ability, std::slice::from_ref(&ability))
    else {
        panic!("a static rule")
    };
    assert_eq!(rule.program.kind, ProgramKind::ContinuousContribution);
    assert_eq!(
        rule.program.operations,
        [
            Operation::EmitProhibition {
                act: ProhibitedAct::EntersUntappedUnderOpponent,
                predicate: Some(ObjectPredicate::CardTypes(
                    vizier_content_magic::RegionCardType::Instant.runtime_bit()
                )),
                inputs: Vec::new(),
            },
            Operation::Return,
        ]
    );
}
