// Cardpack round-trip, rules-text and catalog-validation coverage for the ICE
// activated keyword clauses. Included into the artifact test module so it
// shares that module's cardpack helpers.
    fn assert_required_color_and_combined_effects_round_trip_and_render() {
        let source = crate::compiler_activated_keyword_tests::ICE_ACTIVATED_SOURCES.join("\n");
        let artifact = compile_oracle_fixture_artifact(&source, &evidence_for(&source)).unwrap();
        let loaded = load_cardpack(&artifact).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), artifact);

        let mut rendered = loaded
            .catalog
            .cards
            .iter()
            .map(|card| {
                RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
                    .render_card(card.id)
                    .plain_text(&loaded.catalog)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        rendered.sort();
        let mut expected = vec![
            "{3}, {T}: Target creature gains first strike until end of turn.".to_owned(),
            "{2}, {T}: Target creature with power 3 or less gains flying until end of turn."
                .to_owned(),
            "{1}{W}: Target green creature gains first strike until end of turn.".to_owned(),
            "{0}: This creature gets -1/-0 and gains flying until end of turn.".to_owned(),
        ];
        expected.sort();
        assert_eq!(rendered, expected);

        let ranger_name = loaded
            .catalog
            .registries
            .card_names
            .id_for("Kelsinko Ranger")
            .unwrap();
        let ranger = loaded
            .catalog
            .cards
            .iter()
            .find(|card| card.name == ranger_name)
            .unwrap();
        let ability = loaded.catalog.face(ranger.default_face).unwrap().abilities[0];
        assert!(matches!(
            &loaded.catalog.ability(ability).unwrap().targets[0].predicate,
            TargetPredicate::PermanentCharacteristics { required_colors, .. }
                if required_colors == &[ManaColor::Green]
        ));
        let original_hash = loaded.catalog.canonical_hash();
        let mut unrestricted = loaded.catalog.clone();
        let TargetPredicate::PermanentCharacteristics {
            required_colors, ..
        } = &mut unrestricted.abilities[usize::try_from(ability.index()).unwrap()].targets[0]
            .predicate
        else {
            panic!("required-color target")
        };
        required_colors.clear();
        assert_ne!(original_hash, unrestricted.canonical_hash());

        let mut malformed = loaded.clone();
        let TargetPredicate::PermanentCharacteristics {
            required_colors, ..
        } = &mut malformed.catalog.abilities[usize::try_from(ability.index()).unwrap()].targets[0]
            .predicate
        else {
            panic!("required-color target")
        };
        required_colors.push(ManaColor::Green);
        malformed.manifest.catalog_hash = malformed.catalog.canonical_hash();
        assert_eq!(encode_cardpack(&malformed), Err(ArtifactError::InvalidReference));
    }
