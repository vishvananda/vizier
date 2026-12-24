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
            "{2}, {T}: Target creature with power 3 or less gains flying until end of turn.".to_owned(),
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
        let index = usize::try_from(ability.index()).unwrap();
        // Node lowering reads "green creature" as the object predicate.
        let creature = vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit());
        assert_eq!(
            loaded.catalog.abilities[index].targets[0].predicate,
            TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::All(vec![
                    creature.clone(),
                    vizier_rules::ObjectPredicate::Colors(ManaColor::Green.runtime_bit()),
                ]),
                inputs: vec![],
            }
        );
        let original_hash = loaded.catalog.canonical_hash();
        let mut unrestricted = loaded.catalog.clone();
        unrestricted.abilities[index].targets[0].predicate = TargetPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: creature.clone(),
            inputs: vec![],
        };
        assert_ne!(original_hash, unrestricted.canonical_hash());

        // Admission refuses a predicate that reads an input it lacks, an
        // unread or unregistered input and an unknown color bit.
        for (predicate, inputs) in [
            (vizier_rules::ObjectPredicate::Subtype(0), vec![]),
            (
                creature.clone(),
                vec![crate::TargetPredicateInput::Controller],
            ),
            (
                vizier_rules::ObjectPredicate::Subtype(0),
                vec![crate::TargetPredicateInput::Subtype(SubtypeId::from_index(
                    u32::MAX,
                ))],
            ),
            (
                vizier_rules::ObjectPredicate::ControlledBy(0),
                vec![crate::TargetPredicateInput::Subtype(SubtypeId::from_index(
                    0,
                ))],
            ),
            (vizier_rules::ObjectPredicate::Colors(1 << 5), vec![]),
            (vizier_rules::ObjectPredicate::Keyword(i64::MAX), vec![]),
        ] {
            let mut malformed = loaded.clone();
            malformed.catalog.abilities[index].targets[0].predicate = TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate,
                inputs,
            };
            malformed.manifest.catalog_hash = malformed.catalog.canonical_hash();
            assert_eq!(
                encode_cardpack(&malformed),
                Err(ArtifactError::InvalidReference)
            );
        }
    }
