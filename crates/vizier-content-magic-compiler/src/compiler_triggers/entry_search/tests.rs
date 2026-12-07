use super::*;

pub(crate) fn entry_search_compiles_renders_and_roundtrips_without_identity() {
    let base = crate::default_ruleset().unwrap();
    for entry in ["enters", "enters the battlefield"] {
        let oracle = format!(
            "When this creature {entry}, you may search your library for a basic land card, reveal it, put it into your hand, then shuffle."
        );
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000004715", "name":"Generic Recruiter",
            "layout":"normal", "type_line":"Artifact Creature — Scout", "mana_cost":"{2}",
            "power":"3", "toughness":"4", "oracle_text":oracle,
        });
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &base).unwrap();
        let spec = &compiled.abilities[0].spec;
        assert!(matches!(
            spec.effects.as_slice(),
            [EffectSpec::Primitive(EffectPrimitive::SearchRegion {
                optional: true,
                ..
            })]
        ));
        let choice = spec.resolution_object_choice.as_ref().unwrap();
        assert_eq!(
            (choice.minimum, choice.maximum, choice.reveal),
            (0, 1, true)
        );
        assert_eq!(
            choice.predicate,
            crate::TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Library,
                card_types: vec![crate::PermanentType::Land],
                required_supertypes: vec!["Basic".to_owned()],
                required_subtypes: Vec::new(),
            }
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        assert!(
            catalog.abilities[0]
                .traits
                .contains(&crate::AbilityTrait::OptionalResolution)
        );
        crate::catalog_ability_shapes(&catalog).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            oracle.replace("enters the battlefield", "enters")
        );
    }
}
