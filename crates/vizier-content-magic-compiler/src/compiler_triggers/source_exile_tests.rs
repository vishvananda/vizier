use crate::{AbilityAst, EffectRecipient, EffectSpec, LinkedExileProcedureKind};

pub(crate) fn source_bound_exile_compiles_renders_and_roundtrips() {
    let ruleset = crate::default_ruleset().unwrap();
    for target in [
        "nonland permanent an opponent controls",
        "creature",
        "artifact or creature",
        "artifact or creature an opponent controls",
        "artifact or enchantment you control",
        "artifact you control",
        "enchantment an opponent controls",
        "creature or enchantment an opponent controls",
        "creature or planeswalker an opponent controls",
        "artifact or creature you control",
    ] {
        let oracle = format!(
            "When this enchantment enters, exile target {target} until this enchantment leaves the battlefield."
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009201",
            "name": "Generic Temporary Prison", "layout": "normal",
            "mana_cost": "{W}", "type_line": "Enchantment", "oracle_text": oracle
        });
        let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compile");
        let AbilityAst::TriggeredEffects {
            effects, targets, ..
        } = &card.abilities[0].ast
        else {
            panic!("trigger");
        };
        assert_eq!(
            effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::ManageLinkedExile {
                    recipient: EffectRecipient::Target,
                    kind: LinkedExileProcedureKind::WhileSourceRemains
                }
            )]
        );
        if target.contains(" or ") {
            let (first, rest) = target.split_once(" or ").unwrap();
            let second = rest.split(' ').next().unwrap();
            let kind = |word: &str| match word {
                "artifact" => crate::PermanentType::Artifact,
                "creature" => crate::PermanentType::Creature,
                "enchantment" => crate::PermanentType::Enchantment,
                "planeswalker" => crate::PermanentType::Planeswalker,
                other => panic!("unexpected permanent type {other}"),
            };
            let expected = vec![kind(first), kind(second)];
            let expected = if target.ends_with("you control") {
                crate::TargetSpecPredicate::SourceControllerPermanentTypes(expected)
            } else if target.ends_with("an opponent controls") {
                crate::TargetSpecPredicate::OpponentPermanentTypes(expected)
            } else {
                crate::TargetSpecPredicate::PermanentTypes(expected)
            };
            assert_eq!(targets[0].predicate, expected, "{target}");
        }
        let program =
            crate::compiler_linked_exile::lower_effect(&effects[0], crate::AbilityKind::Triggered)
                .unwrap();
        assert!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, vizier_rules::Operation::ConstInt { value: 7, .. }))
        );
        if target == "nonland permanent an opponent controls" {
            assert!(
                matches!(&targets[0].predicate, crate::TargetSpecPredicate::PermanentCharacteristics {
                required_types, excluded_types, controller: crate::TargetSpecControllerRelation::OpponentOfSourceController, owner: crate::TargetSpecOwnerRelation::Any, ..
            } if required_types.is_empty() && excluded_types == &[crate::PermanentType::Land])
            );
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
        )
        .unwrap()
        .catalog;
        let report = vizier_content_magic::RulesTextRenderer::new(
            &catalog,
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), oracle);
    }
}
