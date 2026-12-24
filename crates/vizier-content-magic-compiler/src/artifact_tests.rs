mod tests {
    use crate::*;
    use crate::{AbilityZone, ManaColor, ManaKind, SubtypeId, TargetPredicate, load_cardpack};

    const SECTION_COUNT: u16 = 4;

    const CARDS: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    ));

    fn evidence() -> EvidenceManifest {
        evidence_for(CARDS)
    }

    include!("artifact_delayed_zone_assertions.rs");
    include!("artifact_keyword_tests.rs");
    include!("artifact_target_predicate_tests.rs");
    include!("artifact_paid_mana_assertions.rs");

    fn evidence_for(source: &str) -> EvidenceManifest {
        let ruleset = default_ruleset().expect("ruleset");
        let cards = source
            .lines()
            .map(|line| compile_oracle_fixture(line, &ruleset).expect("compiled card"))
            .collect::<Vec<_>>();
        draft_evidence(&cards).expect("evidence draft")
    }

    fn artifact_versions(bytes: &[u8]) -> (u16, Vec<(u16, u16)>) {
        let artifact = u16::from_le_bytes(bytes[8..10].try_into().expect("artifact version"));
        let sections = section_headers(bytes)
            .into_iter()
            .map(|header| {
                (
                    u16::from_le_bytes(bytes[header..header + 2].try_into().expect("section tag")),
                    u16::from_le_bytes(
                        bytes[header + 2..header + 4]
                            .try_into()
                            .expect("section version"),
                    ),
                )
            })
            .collect();
        (artifact, sections)
    }

    fn section_headers(bytes: &[u8]) -> Vec<usize> {
        let mut headers = Vec::new();
        let mut position = 12;
        for _ in 0..SECTION_COUNT {
            headers.push(position);
            let length = u32::from_le_bytes(
                bytes[position + 4..position + 8]
                    .try_into()
                    .expect("section length"),
            );
            position += 40 + usize::try_from(length).expect("section length fits usize");
        }
        headers
    }

    #[test]
    fn artifact_round_trip_is_byte_deterministic_without_source_parsing() {
        crate::compiler_granted_aura_trigger_tests::assert_packet_contracts();
        crate::compiler_activated::loyalty::tests::loyalty_costs_compile_lower_decode_and_render_without_card_identity();
        crate::compiler_activated::loyalty::tests::printed_planeswalker_exemplar_clauses_compile();

        crate::keyword_layout_tests::assert_protection_order_preserves_canonical_and_current_text();
        crate::keyword_layout_tests::assert_infect_reminder_respects_policy();
        crate::rules_text_keyword_position_tests::catalogs_without_keyword_positions_preserve_pinned_artifact_bytes();
        crate::compiler_haunt::tests::assert_support();
        crate::compiler_soulbond::tests::assert_support();
        crate::compiler_attached_oracle_tests::assert_packet_parsing();
        crate::compiler_attached_oracle_tests::attached_oracle_artifacts_and_source_blind_text_round_trip();
        let evidence = evidence();
        let text = evidence.to_text();
        assert_eq!(
            EvidenceManifest::from_text(&text).expect("parsed evidence"),
            evidence
        );
        let first = compile_oracle_fixture_artifact(CARDS, &evidence).expect("first artifact");
        let second = compile_oracle_fixture_artifact(CARDS, &evidence).expect("second artifact");
        assert_eq!(first, second);

        let loaded = load_cardpack(&first).expect("loaded artifact");
        assert_eq!(loaded.catalog.cards.len(), 11);
        assert_eq!(loaded.coverage.cards.len(), 11);
        assert_eq!(loaded.artifact_hash, artifact_hash(&first));
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), first);
    }

    #[test]
    fn artifact_round_trip_keeps_waterbend_and_loyalty_flags_distinct() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f970","name":"Generic Flag Subject","layout":"normal","type_line":"Planeswalker","loyalty":"5","oracle_text":"Waterbend {2}: Draw a card.\n+1: Draw a card."}"#;
        let card = compile_oracle_fixture(source, &default_ruleset().unwrap()).unwrap();
        let evidence = draft_evidence(&[card]).unwrap();
        let bytes = compile_oracle_fixture_artifact(source, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        let activations = loaded
            .catalog
            .abilities
            .iter()
            .filter_map(|ability| ability.activation.as_ref())
            .collect::<Vec<_>>();
        assert_eq!(activations.len(), 2);
        assert_eq!(
            activations[0].dynamic_mana_cost,
            Some(ActivationManaCost::Waterbend)
        );
        assert_eq!(activations[0].loyalty_cost, None);
        assert_eq!(activations[1].dynamic_mana_cost, None);
        assert_eq!(activations[1].loyalty_cost, Some(LoyaltyCost::Fixed(1)));
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
    }

    #[test]
    fn source_mana_cost_activation_round_trips_without_aliasing_waterbend() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f971","name":"Generic Cost Subject","layout":"normal","type_line":"Artifact","oracle_text":"{1}: Draw a card."}"#;
        let bytes = compile_oracle_fixture_artifact(source, &evidence_for(source)).unwrap();
        let baseline = load_cardpack(&bytes).unwrap();
        for dynamic in [
            ActivationManaCost::AttachedObjectManaCost,
            ActivationManaCost::SourceObjectManaCost,
        ] {
            let mut sample = baseline.clone();
            let activation = sample.catalog.abilities[0].activation.as_mut().unwrap();
            activation.mana_cost = None;
            activation.dynamic_mana_cost = Some(dynamic);
            sample.manifest.catalog_hash = sample.catalog.canonical_hash();
            let encoded = encode_cardpack(&sample).unwrap();
            let decoded = load_cardpack(&encoded).unwrap();
            assert_eq!(
                decoded.catalog.abilities[0]
                    .activation
                    .as_ref()
                    .unwrap()
                    .dynamic_mana_cost,
                Some(dynamic)
            );
            assert_eq!(encode_cardpack(&decoded).unwrap(), encoded);
        }
    }

    #[test]
    fn artifact_round_trip_preserves_activation_step_windows() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000326","name":"Generic Step Source","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}. Activate only during the end of combat step."}"#;
        let bytes = compile_oracle_fixture_artifact(source, &evidence_for(source))
            .expect("compiled step window");
        let baseline = load_cardpack(&bytes).expect("loaded step window");
        assert_eq!(
            baseline.catalog.abilities[0]
                .activation
                .as_ref()
                .unwrap()
                .timing,
            ActivationTiming::during_step(TriggerStep::EndOfCombat, false)
        );
        for step in [
            TriggerStep::Upkeep,
            TriggerStep::Draw,
            TriggerStep::BeginningOfCombat,
            TriggerStep::EndOfCombat,
            TriggerStep::End,
        ] {
            for on_activators_turn in [true, false] {
                let timing = ActivationTiming::during_step(step, on_activators_turn);
                let mut sample = baseline.clone();
                sample.catalog.abilities[0]
                    .activation
                    .as_mut()
                    .unwrap()
                    .timing = timing;
                sample.manifest.catalog_hash = sample.catalog.canonical_hash();
                let bytes = encode_cardpack(&sample).expect("encoded step window");
                let loaded = load_cardpack(&bytes).expect("loaded step window");
                assert_eq!(
                    loaded.catalog.abilities[0]
                        .activation
                        .as_ref()
                        .expect("activation")
                        .timing,
                    timing
                );
                assert_eq!(
                    encode_cardpack(&loaded).expect("re-encoded step window"),
                    bytes
                );
            }
        }
    }

    #[test]
    fn checked_vertical_slice_binds_source_and_compiler() {
        let published = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cardpacks/vertical-slice.vzc"
        ));
        let loaded = load_cardpack(published).expect("published vertical slice");

        assert_eq!(
            loaded.manifest.source_hash,
            card_source_hash(CARDS.as_bytes())
        );
        #[cfg(feature = "oracle-grammar")]
        assert_eq!(
            loaded.manifest.compiler_hash,
            OracleGrammarCompiler::compiler_hash()
        );
    }

    #[test]
    fn source_only_card_addition_preserves_format_versions() {
        const ADDED_CARD: &str = r#"{"oracle_id":"00000000-0000-0000-0000-000000009999","name":"Scale Test Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#;
        let before =
            compile_oracle_fixture_artifact(CARDS, &evidence()).expect("baseline artifact");
        let source = format!("{CARDS}{ADDED_CARD}\n");
        let after = compile_oracle_fixture_artifact(&source, &evidence_for(&source))
            .expect("source-only extended artifact");

        assert_ne!(before, after);
        assert_eq!(artifact_versions(&before), artifact_versions(&after));
        assert_eq!(
            load_cardpack(&after)
                .expect("extended pack")
                .catalog
                .cards
                .len(),
            12
        );
    }

    #[test]
    fn artifact_round_trip_preserves_original_set_provenance() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000009998","name":"Provenance Golem","original_set_codes":["ARN","ATQ"],"layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Golem","oracle_text":"","power":"1","toughness":"1"}"#;
        let artifact =
            compile_oracle_fixture_artifact(source, &evidence_for(source)).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert_eq!(
            loaded.catalog.cards[0]
                .original_set_codes
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["ARN", "ATQ"]
        );
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_original_expansion_rules() {
        let source = concat!(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009996","name":"Generic Bottle","original_set_codes":["ARN"],"layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"Whenever one or more other nontoken permanents with a name originally printed in the Arabian Nights expansion are on the battlefield, their controllers sacrifice them.\nPlayers can't cast spells or play lands with a name originally printed in the Arabian Nights expansion."}"#,
            "\n",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009997","name":"Generic Sylex","original_set_codes":["ATQ"],"layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{1}, {T}: Each nontoken permanent with a name originally printed in the Antiquities expansion is sacrificed by its controller."}"#,
        );
        let artifact =
            compile_oracle_fixture_artifact(source, &evidence_for(source)).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(loaded.catalog.programs.iter().any(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::Select {
                        selector: vizier_rules::SelectorKind::ObjectsInSetWithOriginalExpansion,
                        ..
                    }
                )
            })
        }));
        assert!(loaded.catalog.programs.iter().any(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::EmitRestriction {
                        kind: vizier_rules::RestrictionKind::CantCastSpellsOrPlayLandsFromOriginalExpansion,
                        ..
                    }
                )
            })
        }));
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_hidden_zone_and_linked_exile_contracts() {
        crate::compiler_triggers::source_bound_exile_compiles_renders_and_roundtrips();
        let source = concat!(
            r#"{"oracle_id":"c79b9187-cbfe-43a0-bdc8-4f7e0d215607","name":"Ring of Ma'rûf","layout":"normal","mana_cost":"{5}","type_line":"Artifact","oracle_text":"{5}, {T}, Exile this artifact: The next time you would draw a card this turn, instead put a card you own from outside the game into your hand."}"#,
            "\n",
            r#"{"oracle_id":"dc81069b-b2cf-44b3-98fc-45bb24b815cb","name":"Sindbad","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Human","oracle_text":"{T}: Draw a card and reveal it. If it isn't a land card, discard it.","power":"1","toughness":"1"}"#,
            "\n",
            r#"{"oracle_id":"ec85a375-fe38-4b11-af0e-f2b466181dd7","name":"Goblin Artisans","layout":"normal","mana_cost":"{R}","type_line":"Creature — Goblin Artificer","oracle_text":"{T}: Flip a coin. If you win the flip, draw a card. If you lose the flip, counter target artifact spell you control that isn't the target of an ability from another creature named Goblin Artisans.","power":"1","toughness":"1"}"#,
            "\n",
            r#"{"oracle_id":"05f20087-416f-4928-a0ab-6d0d2ca2ad05","name":"Tawnos's Coffin","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"You may choose not to untap this artifact during your untap step.\n{3}, {T}: Exile target creature and all Auras attached to it. Note the number and kind of counters that were on that creature. When this artifact leaves the battlefield or becomes untapped, return that exiled card to the battlefield under its owner's control tapped with the noted number and kind of counters on it. If you do, return the other exiled cards to the battlefield under their owner's control attached to that permanent."}"#,
        );
        let artifact =
            compile_oracle_fixture_artifact(source, &evidence_for(source)).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(loaded.catalog.programs.iter().any(|program| {
            vizier_content_magic::is_outside_game_card_draw_replacement(program)
        }));
        for kind in [
            vizier_rules::ActionKind::DrawRevealDiscardUnlessCardTypes,
            vizier_rules::ActionKind::ManageLinkedExile,
        ] {
            assert!(loaded.catalog.programs.iter().any(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::ApplyAction { kind: actual, .. }
                            if *actual == kind
                    )
                })
            }));
        }
        assert!(loaded.catalog.abilities.iter().any(|ability| {
            ability.targets.iter().any(|target| {
                matches!(
                    target.predicate,
                    TargetPredicate::SpellCharacteristics { .. }
                )
            })
        }));
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_permanent_type_unions() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000000c","name":"Typed Disenchant","layout":"normal","mana_cost":"{1}{W}","type_line":"Instant","oracle_text":"Destroy target artifact or enchantment."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled union");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let predicate = &loaded.catalog.abilities[0].targets[0].predicate;

        assert!(matches!(
            predicate,
            TargetPredicate::PermanentTypes(card_types) if card_types.len() == 2
        ));
    }

    #[test]
    fn artifact_round_trip_preserves_object_numeric_target_comparisons() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000905","name":"Generic Detonation","layout":"normal","mana_cost":"{X}{R}","type_line":"Sorcery","oracle_text":"Destroy target artifact with mana value X. It can't be regenerated. Generic Detonation deals X damage to that artifact's controller."}"#;
        let artifact =
            compile_oracle_fixture_artifact(source, &evidence_for(source)).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(matches!(
            &loaded.catalog.abilities[0].targets[0].predicate,
            TargetPredicate::ObjectNumericComparison(TargetNumericComparison {
                role: TargetObjectRole::Permanent,
                required_types,
                value: TargetNumericValue::ManaValue,
                comparison: TargetComparison::Equal,
                operand: NumberExpr::Variable(NumberVariable::ChosenX),
            }) if required_types == &[loaded.catalog.registries.card_types.id_for("Artifact").expect("artifact type")]
        ));
        assert_eq!(
            encode_cardpack(&loaded).expect("re-encoded artifact"),
            artifact
        );
    }

    #[test]
    fn artifact_round_trip_preserves_source_only_static_selectors() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000303","name":"Generic Armored Beast","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Turtle","oracle_text":"This creature gets +0/+3 as long as it's untapped.","power":"2","toughness":"4"}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled source selector");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let selector = &loaded.catalog.abilities[0].static_contributions[0].selector;

        assert_eq!(selector.object_relation, StaticObjectRelation::Source);
        assert_eq!(selector.tapped, Some(false));
        crate::compiler_opponent_counter_pump::tests::opponent_counter_modifier_is_typed_and_not_a_source_counter_modifier();
    }

    #[test]
    fn artifact_round_trip_preserves_target_bound_delayed_zone_triggers() {
        assert_target_bound_delayed_zone_triggers();
    }

    #[test]
    fn artifact_round_trip_preserves_source_bound_phasing() {
        let source = r#"{"oracle_id":"c753e9e3-9374-4e3c-8622-94576a8c1da3","name":"Oubliette","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Enchantment","oracle_text":"When this enchantment enters, target creature phases out until this enchantment leaves the battlefield. Tap that creature as it phases in this way."}"#;
        let evidence = evidence_for(source);
        let artifact = compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(loaded.catalog.programs.iter().any(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::PhaseOutUntilSourceLeaves,
                        ..
                    }
                )
            })
        }));
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_optional_untap_and_random_discard_cost() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000304","name":"Generic Battle Device","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"You may choose not to untap this artifact during your untap step.\n{2}, {T}: Target creature gets +2/-2 for as long as this artifact remains tapped."}
{"oracle_id":"00000000-0000-4000-8000-000000000305","name":"Generic Coral Device","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{1}, Discard a card at random: Target creature gets +2/+2 until end of turn."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let cards = source
            .lines()
            .map(|line| crate::compile_oracle_fixture(line, &ruleset).expect("compiled card"))
            .collect::<Vec<_>>();
        let evidence = draft_evidence(&cards).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(loaded.catalog.abilities.iter().any(|ability| {
            ability.additional_costs == [AdditionalCostDefinition::DiscardRandomCards(1)]
        }));
        assert!(loaded.catalog.programs.iter().any(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ConstDuration {
                        value: vizier_rules::DurationKind::WhileSourceRemainsTapped,
                        ..
                    }
                )
            })
        }));
        assert!(loaded.catalog.programs.iter().any(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::EmitRestriction {
                        kind: vizier_rules::RestrictionKind::MayChooseNotToUntapSource,
                        inputs,
                    } if inputs.is_empty()
                )
            })
        }));
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_composed_trigger_events_and_activation_filters() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000247","name":"Generic Powerleech","layout":"normal","mana_cost":"{G}{G}","type_line":"Enchantment","oracle_text":"Whenever an artifact an opponent controls becomes tapped or an opponent activates an artifact's ability without {T} in its activation cost, you gain 1 life."}"#;
        let artifact = compile_oracle_fixture_artifact(source, &evidence_for(source))
            .expect("trigger artifact");
        let loaded = load_cardpack(&artifact).expect("loaded trigger artifact");
        let trigger = loaded.catalog.abilities[0]
            .trigger
            .as_ref()
            .expect("trigger definition");

        assert_eq!(
            trigger.additional_events,
            [TriggerEventKind::AbilityActivated]
        );
        assert_eq!(
            trigger.activation_cost_filter,
            TriggerActivationCostFilter::DoesNotTapSource
        );
        assert_eq!(
            trigger.activation_kind_filter,
            TriggerActivationKindFilter::Any
        );
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_target_untap_step_restriction() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000306","name":"Generic Gremlin","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Gremlin","oracle_text":"You may choose not to untap this creature during your untap step.\n{T}: Tap target artifact. It doesn't untap during its controller's untap step for as long as this creature remains tapped.","power":"1","toughness":"1"}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled restriction");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(loaded.catalog.programs.iter().any(|program| matches!(
            vizier_content_magic::decode_created_replacement(program),
            Some(vizier_content_magic::CreatedReplacement::UntapDuringControllersUntapStep { .. })
        )));
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_attachment_targets_and_destruction_replacements() {
        let source = r#"{"oracle_id":"da2f0d16-3cb4-492d-8535-52a31dbae95e","name":"Pyramids","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"{2}: Choose one —\n• Destroy target Aura attached to a land.\n• The next time target land would be destroyed this turn, remove all damage marked on it instead.","color_identity":[]}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled modal replacement");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(loaded.catalog.abilities.iter().any(|ability| {
            matches!(
                ability.targets.first().map(|target| &target.predicate),
                Some(crate::TargetPredicate::PermanentAttachedToTypes { .. })
            )
        }));
        assert!(loaded.catalog.programs.iter().any(|program| matches!(
            vizier_content_magic::decode_created_replacement(program),
            Some(vizier_content_magic::CreatedReplacement::DestructionRemoveDamage { .. })
        )));
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
        assert_attachment_controller_target_round_trip();
        assert_conditional_blast_modes_round_trip();
    }

    #[test]
    fn artifact_round_trip_preserves_permanent_absence_state_triggers() {
        let source = r#"{"oracle_id":"383e9005-5869-4d1d-917d-30e5f214fbd9","name":"Drop of Honey","layout":"normal","mana_cost":"{G}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, destroy the creature with the least power. It can't be regenerated. If two or more creatures are tied for least power, you choose one of them.\nWhen there are no creatures on the battlefield, sacrifice this enchantment.","colors":["G"],"color_identity":["G"]}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled state trigger");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(loaded.catalog.abilities.iter().any(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == crate::TriggerEventKind::StateTrigger
                    && trigger.step.is_none()
                    && matches!(
                        &trigger.observation_condition,
                        Some(
                            vizier_content_magic::TriggerObservationCondition::PermanentSet(
                                crate::PermanentSetCondition { negated: true, .. }
                            )
                        )
                    )
                    && trigger.intervening_condition.is_none()
            })
        }));
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_permanent_characteristic_constraints() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000013c","name":"Typed Terror","layout":"normal","mana_cost":"{1}{B}","type_line":"Instant","oracle_text":"Destroy target nonartifact, nonblack creature. It can't be regenerated."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled constraints");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        // The spell lowers through its nodes; its target reads the object
        // predicate.
        assert_eq!(
            loaded.catalog.abilities[0].targets[0].predicate,
            TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::All(vec![
                    vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                    vizier_rules::ObjectPredicate::Not(Box::new(
                        vizier_rules::ObjectPredicate::CardTypes(
                            PermanentType::Artifact.runtime_bit(),
                        ),
                    )),
                    vizier_rules::ObjectPredicate::Not(Box::new(
                        vizier_rules::ObjectPredicate::Colors(ManaColor::Black.runtime_bit()),
                    )),
                ]),
                inputs: Vec::new(),
            }
        );
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_blocking_creature_targets() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000000d","name":"Typed Blocking Pump","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"Target blocking creature gets +7/+7 until end of turn."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled pump");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        // Node lowering expresses "blocking creature" as the object
        // predicate.
        assert_eq!(
            loaded.catalog.abilities[0].targets[0].predicate,
            TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::All(vec![
                    vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                    vizier_rules::ObjectPredicate::Blocking,
                ]),
                inputs: vec![],
            }
        );

        let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000010d","name":"Typed Assassin","layout":"normal","type_line":"Creature — Human Assassin","oracle_text":"{T}: Destroy target tapped creature.","power":"1","toughness":"1"}"#;
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled activated destroy");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert_eq!(
            loaded.catalog.abilities[0].targets[0].predicate,
            TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::All(vec![
                    vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                    vizier_rules::ObjectPredicate::Tapped,
                ]),
                inputs: vec![],
            }
        );

        let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011d","name":"Typed Unblockable Guide","layout":"normal","type_line":"Creature — Dwarf","oracle_text":"{T}: Target creature with power 2 or less can't be blocked this turn.","power":"1","toughness":"1"}"#;
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled unblockable guide");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert_eq!(
            loaded.catalog.abilities[0].targets[0].predicate,
            TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::All(vec![
                    vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                    vizier_rules::ObjectPredicate::Compare {
                        number: vizier_rules::ObjectNumber::Power,
                        comparison: vizier_rules::IntegerComparison::LessThanOrEqual,
                        value: 2,
                    },
                ]),
                inputs: vec![],
            }
        );
        for (source, expected) in [
            (
                r#"{"oracle_id":"00000000-0000-0000-0000-00000000020d","name":"Typed Paladin","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Creature — Human Knight","oracle_text":"{W}{W}, {T}: Destroy target black permanent.","power":"3","toughness":"3"}"#,
                TargetPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::Permanent,
                    predicate: vizier_rules::ObjectPredicate::Colors(
                        ManaColor::Black.runtime_bit(),
                    ),
                    inputs: vec![],
                },
            ),
            (
                r#"{"oracle_id":"00000000-0000-0000-0000-00000000030d","name":"Typed Demolition Team","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Dwarf","oracle_text":"{T}: Destroy target Wall.","power":"1","toughness":"1"}"#,
                TargetPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::Permanent,
                    predicate: vizier_rules::ObjectPredicate::Subtype(0),
                    // The registry orders the card's Dwarf before Wall.
                    inputs: vec![crate::TargetPredicateInput::Subtype(SubtypeId::from_index(
                        1,
                    ))],
                },
            ),
            (
                r#"{"oracle_id":"00000000-0000-0000-0000-00000000040d","name":"Typed Deathgrip","layout":"normal","mana_cost":"{B}{B}","type_line":"Enchantment","oracle_text":"{B}{B}: Counter target green spell."}"#,
                TargetPredicate::SpellColors(vec![ManaColor::Green]),
            ),
        ] {
            let card =
                crate::compile_oracle_fixture(source, &ruleset).expect("compiled typed target");
            let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
            let artifact =
                crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
            let loaded = load_cardpack(&artifact).expect("loaded artifact");
            let actual = &loaded.catalog.abilities[0].targets[0].predicate;
            assert_eq!(actual, &expected);
        }
    }

    #[test]
    fn artifact_round_trip_preserves_combat_block_trigger_filter() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000050d","name":"Typed Basilisk","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Basilisk","oracle_text":"Whenever this creature blocks or becomes blocked by a non-Wall creature, destroy that creature at end of combat.","power":"2","toughness":"4"}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled combat trigger");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let trigger = loaded.catalog.abilities[0]
            .trigger
            .as_ref()
            .expect("trigger metadata");

        assert_eq!(trigger.event, crate::TriggerEventKind::CombatBlock);
        assert_eq!(trigger.subject, crate::TriggerSubject::Any);
        assert!(matches!(
            &trigger.object_filter,
            Some(TargetPredicate::PermanentWithoutSubtypes(subtypes)) if subtypes.len() == 1
        ));

        let attacker_source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000051d","name":"Typed Ram","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature — Sheep","oracle_text":"At the beginning of combat on your turn, this creature gains banding until end of combat.\nWhenever this creature becomes blocked by a Wall, destroy that Wall at end of combat.","power":"1","toughness":"1"}"#;
        let card = crate::compile_oracle_fixture(attacker_source, &ruleset)
            .expect("compiled attacker trigger");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(attacker_source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let step_trigger = loaded.catalog.abilities[0]
            .trigger
            .as_ref()
            .expect("step trigger metadata");
        assert_eq!(
            step_trigger.step,
            Some(crate::TriggerStep::BeginningOfCombat)
        );
        let trigger = loaded.catalog.abilities[1]
            .trigger
            .as_ref()
            .expect("attacker trigger metadata");
        assert_eq!(trigger.subject, crate::TriggerSubject::CombatAttacker);
        assert!(matches!(
            &trigger.object_filter,
            Some(TargetPredicate::PermanentSubtypes(subtypes)) if subtypes.len() == 1
        ));
    }

    #[test]
    fn artifact_round_trip_preserves_spell_or_permanent_targets() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000000e","name":"Typed Lace","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Target spell or permanent becomes blue."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled color change");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(matches!(
            &loaded.catalog.abilities[0].targets[0].predicate,
            TargetPredicate::SpellOrPermanent
        ));

        let modal = r#"{"oracle_id":"00000000-0000-0000-0000-000000000238","name":"Typed Blast","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Choose one —\n• Counter target red spell.\n• Destroy target red permanent."}"#;
        let card = crate::compile_oracle_fixture(modal, &ruleset).expect("compiled modal blast");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(modal, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        // A modal program binds the target of each mode independently.
        let choice = loaded.catalog.abilities[0].mode_choice.as_ref().unwrap();
        assert_eq!(choice.modes.len(), 2);
        assert_eq!(
            choice.modes[0].targets[0].predicate,
            TargetPredicate::SpellColors(vec![ManaColor::Red])
        );
        let mut red = vizier_content_magic::ColorSet::default();
        red.insert(ManaColor::Red);
        assert_eq!(
            choice.modes[1].targets[0].predicate,
            TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::Colors(red.bits()),
                inputs: Vec::new(),
            }
        );
    }

    #[test]
    fn artifact_round_trip_preserves_player_draw_targets() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000000f","name":"Typed Recall","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Target player draws three cards."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled draw");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(matches!(
            &loaded.catalog.abilities[0].targets[0].predicate,
            TargetPredicate::Player
        ));
        assert!(loaded.catalog.programs.iter().any(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::Draw,
                        ..
                    }
                )
            })
        }));
    }

    #[test]
    fn artifact_round_trip_preserves_step_and_source_condition() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011f","name":"Typed Drawing Artifact","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"At the beginning of each player's draw step, if this artifact is untapped, that player draws an additional card."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled draw trigger");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let trigger = loaded.catalog.abilities[0]
            .trigger
            .as_ref()
            .expect("trigger metadata");

        assert_eq!(trigger.step, Some(crate::TriggerStep::Draw));
        assert_eq!(
            trigger.source_tap_condition,
            crate::SourceTapCondition::Untapped
        );
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_promotes_resolution_staging_to_ability() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000401","name":"Generic Sustained Enchantment","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay {W}{W}."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled staged payment");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let ability = loaded
            .catalog
            .abilities
            .iter()
            .find(|ability| ability.resolution_payment.is_some())
            .expect("ability-level resolution payment");

        assert!(ability.trigger.is_some());
        assert!(matches!(
            ability
                .resolution_payment
                .as_ref()
                .map(|payment| &payment.cost),
            Some(vizier_content_magic::ResolutionPaymentCost::Fixed(_))
        ));
        assert!(ability.resolution_sacrifice.is_none());
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_staged_spell_choices_and_dynamic_payment() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000402","name":"Generic Transmutation","layout":"normal","mana_cost":"{U}{U}","type_line":"Sorcery","oracle_text":"Sacrifice an artifact. If you do, search your library for an artifact card. If that card's mana value is less than or equal to the sacrificed artifact's mana value, put it onto the battlefield. If it's greater, you may pay {X}, where X is the difference. If you do, put it onto the battlefield. If you don't, put it into its owner's graveyard. Then shuffle."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled staged search spell");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let ability = &loaded.catalog.abilities[0];

        assert!(matches!(
            ability.resolution_object_choice.as_deref(),
            Some(vizier_content_magic::ResolutionObjectChoiceDefinition {
                predicate: vizier_content_magic::TargetPredicate::ZoneCards {
                    zone: vizier_content_magic::AbilityZone::Library,
                    card_types,
                    ..
                },
                minimum: 0,
                maximum: 1,
                reveal: false,
                ..
            }) if card_types.len() == 1
        ));
        assert!(matches!(
            ability
                .resolution_payment
                .as_ref()
                .map(|payment| &payment.cost),
            Some(vizier_content_magic::ResolutionPaymentCost::DynamicGeneric(
                vizier_content_magic::ResolutionNumberExpression::SubtractFloorZero {
                    minuend,
                    subtrahend,
                }
            )) if matches!(minuend.as_ref(), vizier_content_magic::ResolutionNumberExpression::ObjectManaValue { object_index: 1 })
                && matches!(subtrahend.as_ref(), vizier_content_magic::ResolutionNumberExpression::ObjectManaValue { object_index: 0 })
        ));
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    /// Every operation of a program with those of its branches.
    fn all_operations(program: &[vizier_rules::Operation]) -> Vec<&vizier_rules::Operation> {
        let mut blocks = vec![program];
        let mut all = Vec::new();
        while let Some(block) = blocks.pop() {
            for operation in block {
                all.push(operation);
                blocks.extend(vizier_rules::register_flow::blocks(operation));
            }
        }
        all
    }

    #[test]
    fn artifact_round_trip_preserves_the_outcomes_of_a_called_coin() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000201","name":"Any Bottle","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{1}, Sacrifice this artifact: Flip a coin. If you win the flip, create a 5/5 colorless Djinn artifact creature token with flying. If you lose the flip, this artifact deals 5 damage to you."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled random outcome");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let mut abilities = loaded.catalog.abilities.iter();
        let (Some(ability), None) = (abilities.next(), abilities.next()) else {
            panic!("one ability holds the flip and its outcomes")
        };
        let program = ability
            .programs
            .resolution
            .and_then(|program| loaded.catalog.program(program))
            .expect("resolution program");
        let operations = all_operations(&program.operations);
        assert!(operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::FlipCalledCoins,
                ..
            }
        )));
        for wanted in [
            vizier_rules::ProposalKind::CreateToken,
            vizier_rules::ProposalKind::Damage,
        ] {
            assert!(
                operations.iter().any(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent { kind, .. } if *kind == wanted
                )),
                "{wanted:?}"
            );
        }
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn source_combat_event_round_trips_and_renders_without_identity_dispatch() {
        use vizier_rules::{ActionKind, Operation};
        let ruleset = default_ruleset().unwrap();
        for (verb, event) in [
            ("attacks", TriggerEventKind::AttackersDeclared),
            ("blocks", TriggerEventKind::BecomesBlocking),
        ] {
            let text = format!(
                "Whenever this creature {verb}, flip a coin. If you lose the flip, remove this creature from combat and tap it."
            );
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-000000000194","name":"Unsteady Sentinel","layout":"normal","mana_cost":"{{1}}{{R}}","type_line":"Creature — Giant","oracle_text":"{text}","power":"3","toughness":"6"}}"#
            );
            let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
            assert_eq!(
                card.abilities[0].spec.trigger.as_ref().unwrap().event,
                event
            );
            let [ability] = card.abilities.as_slice() else {
                panic!("one ability holds the flip and its outcome")
            };
            let operations = all_operations(&ability.program.operations);
            for wanted in [
                ActionKind::FlipCalledCoins,
                ActionKind::ChangeCombatMembership,
            ] {
                assert!(
                    operations.iter().any(
                        |op| matches!(op, Operation::ApplyAction { kind, .. } if *kind == wanted)
                    ),
                    "{wanted:?}"
                );
            }
            assert!(operations.iter().any(|op| matches!(
                op,
                Operation::ConstCombatMembership {
                    value: vizier_rules::CombatMembershipKind::Remove,
                    ..
                }
            )));
            assert!(operations.iter().any(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::TapState,
                    ..
                }
            )));
            assert!(
                operations
                    .iter()
                    .any(|op| matches!(op, Operation::ConstBool { value: true, .. }))
            );
            let evidence = draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let loaded = load_cardpack(&bytes).unwrap();
            assert_eq!(
                loaded.catalog.abilities[0].trigger.as_ref().unwrap().event,
                event
            );
            assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
            let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .unwrap();
            assert_eq!(rendered, text);
            let untap =
                crate::compile_oracle_fixture(&source.replace("tap it.", "untap it."), &ruleset)
                    .unwrap();
            assert!(
                all_operations(&untap.abilities[0].program.operations)
                    .iter()
                    .any(|op| matches!(op, Operation::ConstBool { value: false, .. }))
            );
        }
    }

    #[test]
    fn artifact_round_trip_preserves_controller_graveyard_targets() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000010","name":"Typed Raise Dead","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Return target creature card from your graveyard to your hand."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled return");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert!(matches!(
            &loaded.catalog.abilities[0].targets[0].predicate,
            TargetPredicate::SourceControllerZoneCards {
                zone: AbilityZone::Graveyard,
                card_types,
            } if card_types.len() == 1
        ));
    }

    #[test]
    fn artifact_round_trip_preserves_mana_kind_choices() {
        assert_paid_mana_ability_artifacts_round_trip();
        let source = r#"{"oracle_id":"d3a0b660-358c-41bd-9cd2-41fbf3491b1a","name":"Birds of Paradise","layout":"normal","mana_cost":"{G}","type_line":"Creature — Bird","oracle_text":"Flying\n{T}: Add one mana of any color.","power":"0","toughness":"1","keywords":["Flying"],"produced_mana":["B","G","R","U","W"]}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = compile_oracle_fixture(source, &ruleset).expect("compiled mana choice");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let activation = loaded.catalog.abilities[0]
            .activation
            .as_ref()
            .expect("activation");

        assert_eq!(
            activation.mana_kind_choices,
            [
                ManaKind::White,
                ManaKind::Blue,
                ManaKind::Black,
                ManaKind::Red,
                ManaKind::Green,
            ]
        );
    }

    #[test]
    fn artifact_round_trip_preserves_numeric_activation_conditions() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000240","name":"Typed Archive","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Draw a card. Activate only if you have exactly seven cards in hand.","produced_mana":["C"]}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled activation condition");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let activation = loaded
            .catalog
            .abilities
            .iter()
            .find_map(|ability| {
                ability
                    .activation
                    .as_ref()
                    .filter(|activation| !activation.conditions.is_empty())
            })
            .expect("conditional activation");

        assert_eq!(
            activation.conditions,
            [ActivationCondition {
                value: ActivationConditionValue::ActivatorHandSize,
                comparison: vizier_rules::IntegerComparison::Equal,
                operand: 7,
            }]
        );
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_source_sacrificing_target_pump() {
        use crate::compiler_activated_tests::activation_cost_source;
        let ruleset = default_ruleset().expect("ruleset");
        let effect = "Target creature gets +2/+2 until end of turn.";
        let control_source = activation_cost_source("{1}, {T}", effect, 869);
        let control_card = compile_oracle_fixture(&control_source, &ruleset).expect("control card");
        let control_artifact =
            compile_oracle_fixture_artifact(&control_source, &evidence_for(&control_source))
                .expect("control artifact");
        let control = load_cardpack(&control_artifact).expect("control load");
        for (suffix, disposition) in [
            ("", ActivationSourceDisposition::None),
            (
                ", Sacrifice this artifact",
                ActivationSourceDisposition::Sacrifice,
            ),
            (", Exile this artifact", ActivationSourceDisposition::Exile),
        ] {
            let cost = format!("{{1}}, {{T}}{suffix}");
            let source = activation_cost_source(&cost, effect, 869);
            let card = compile_oracle_fixture(&source, &ruleset).expect("compiled cost");
            let artifact =
                compile_oracle_fixture_artifact(&source, &evidence_for(&source)).expect("artifact");
            let loaded = load_cardpack(&artifact).expect("loaded artifact");
            let mut expected_ability = control.catalog.abilities[0].clone();
            expected_ability
                .activation
                .as_mut()
                .unwrap()
                .source_disposition = disposition;
            // Node display prints each card's own cost.
            assert!(loaded.catalog.abilities[0].display.is_some());
            expected_ability
                .display
                .clone_from(&loaded.catalog.abilities[0].display);
            assert_eq!(loaded.catalog.abilities[0], expected_ability);
            assert_eq!(loaded.catalog.programs, control.catalog.programs);
            let activation = loaded.catalog.abilities[0].activation.as_ref().unwrap();
            assert_eq!(activation.source_disposition, disposition);
            assert!(activation.taps_source);
            assert!(!activation.is_mana_ability);
            assert_eq!(
                activation.mana_cost,
                control.catalog.abilities[0]
                    .activation
                    .as_ref()
                    .unwrap()
                    .mana_cost
            );
            assert_eq!(loaded.artifact_hash, artifact_hash(&artifact));
            assert_eq!(
                encode_cardpack(&loaded).expect("encode loaded pack"),
                artifact
            );
            let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .expect("render cost");
            assert_eq!(rendered, format!("{cost}: {effect}"));
            if disposition != ActivationSourceDisposition::None {
                assert_ne!(
                    card.abilities[0].evidence_hash(),
                    control_card.abilities[0].evidence_hash()
                );
                assert_ne!(
                    loaded.catalog.canonical_hash(),
                    control.catalog.canonical_hash()
                );
                assert_ne!(loaded.artifact_hash, control.artifact_hash);
            }
        }
    }

    #[test]
    fn artifact_round_trip_preserves_activation_source_exile() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000851","name":"Typed Memory Cane","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}, Exile this artifact: Shuffle your graveyard into your library."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled source exile");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let activation = loaded.catalog.abilities[0]
            .activation
            .as_ref()
            .expect("activation");

        assert_eq!(
            activation.source_disposition,
            vizier_content_magic::ActivationSourceDisposition::Exile
        );
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_mana_spend_restrictions() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000813","name":"Generic Workshop","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}{C}{C}. Spend this mana only to cast artifact spells.","produced_mana":["C"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled restricted mana");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let restriction = loaded
            .catalog
            .abilities
            .iter()
            .filter_map(|ability| ability.activation.as_ref())
            .flat_map(|activation| activation.mana_spend_restrictions.iter())
            .next()
            .expect("mana spend restriction");
        let crate::ManaSpendRestrictionDefinition::Term(crate::ManaSpendTerm {
            atom: crate::ManaSpendAtom::Quality(crate::ManaSpendQuality::CardType(card_type)),
            ..
        }) = restriction
        else {
            panic!("cast-spell restriction")
        };
        assert_eq!(
            loaded
                .catalog
                .registries
                .card_types
                .get(*card_type)
                .map(|entry| entry.external_id.as_str()),
            Some("Artifact")
        );
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_resolution_mana_spend_restrictions() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000814","name":"Generic Metamorphosis","layout":"normal","mana_cost":"{G}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nAdd X mana of any one color, where X is 1 plus the sacrificed creature's mana value. Spend this mana only to cast creature spells."}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset)
            .expect("compiled restricted resolution mana");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let [
            crate::ManaSpendRestrictionDefinition::Term(crate::ManaSpendTerm {
                atom: crate::ManaSpendAtom::Quality(crate::ManaSpendQuality::CardType(card_type)),
                ..
            }),
        ] = loaded.catalog.abilities[0]
            .resolution_mana_spend_restrictions
            .as_slice()
        else {
            panic!("one resolution mana restriction")
        };
        assert_eq!(
            loaded
                .catalog
                .registries
                .card_types
                .get(*card_type)
                .map(|entry| entry.external_id.as_str()),
            Some("Creature")
        );
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_round_trip_preserves_dependent_zone_targets_and_ordered_move() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000852","name":"Generic Ordered Recovery","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Put any number of target artifact cards from target player's graveyard on top of their library in any order."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("compiled ordered recovery");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        assert!(matches!(
            &loaded.catalog.abilities[0].targets[1].predicate,
            TargetPredicate::TargetPlayerZoneCards {
                zone: AbilityZone::Graveyard,
                player_target_group: 1,
                card_types,
            } if card_types.len() == 1
        ));
        let program = loaded
            .catalog
            .programs
            .iter()
            .find(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::MoveTargetsToRegionInChosenOrder,
                            ..
                        }
                    )
                })
            })
            .expect("ordered target move program");
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::LegalTargetsInGroup,
                ..
            }
        )));
    }

    #[test]
    fn artifact_round_trip_preserves_conditional_movement_and_resolution_payment() {
        let source = concat!(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000172","name":"Any Jeweled Relic","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\n{T}: Ante this artifact. If you do, put all other cards you own from the ante into your graveyard, then draw a card.","colors":[]}"#,
            "\n",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000173","name":"Any Bronze Relic","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\nThis artifact enters tapped.\n{4}, {T}: Exile this artifact and target nontoken permanent an opponent owns. That player may pay 10 life. If they do, put this card into its owner's graveyard. Otherwise, that player owns this card and you own the other exiled card.","colors":[]}"#,
        );
        let artifact =
            compile_oracle_fixture_artifact(source, &evidence_for(source)).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let payment_ability = loaded
            .catalog
            .abilities
            .iter()
            .find(|ability| {
                matches!(
                    ability
                        .resolution_payment
                        .as_ref()
                        .map(|payment| &payment.cost),
                    Some(ResolutionPaymentCost::Life { amount: 10 })
                )
            })
            .expect("life-payment ability");

        assert_eq!(
            payment_ability.resolution_objects,
            [
                ResolutionObjectDefinition::Source,
                ResolutionObjectDefinition::TargetGroup(1),
            ]
        );
        assert!(matches!(
            &payment_ability.targets[0].predicate,
            TargetPredicate::PermanentCharacteristics {
                owner: TargetOwnerRelation::OpponentOfSourceController,
                nontoken: true,
                ..
            }
        ));
        assert!(loaded.catalog.programs.iter().any(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeZoneMoveThen { .. }
                )
            })
        }));
        let payment = payment_ability.resolution_payment.as_ref().unwrap();
        for (program_id, count) in [
            (payment_ability.programs.resolution, 1),
            (payment.alternate_program, 3),
        ] {
            use vizier_rules::{Operation, QueryKind, RegionKind};
            let program = loaded.catalog.program(program_id.unwrap()).unwrap();
            let Some(Operation::ResolveRegion {
                out: exile,
                kind: RegionKind::Exile,
                owner: None,
            }) = program.operations.first()
            else {
                panic!("arrival region")
            };
            assert_eq!(program.operations.iter().filter(|op|matches!(op, Operation::Query{kind:QueryKind::ImmediateSuccessorInRegion,inputs,..} if inputs.get(1)==Some(exile))).count(),count);
            assert!(!program.operations.iter().any(|op| matches!(
                op,
                Operation::Query {
                    kind: QueryKind::CurrentObject,
                    ..
                }
            )));
        }
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
    }

    #[test]
    fn artifact_accepts_object_value_mana_ability_inputs() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000245","name":"Generic Artifact Priest","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Human Cleric","oracle_text":"{T}, Sacrifice an artifact: Add an amount of {B} equal to the sacrificed artifact's mana value.","power":"1","toughness":"2","produced_mana":["B"]}"#;
        let artifact = compile_oracle_fixture_artifact(source, &evidence_for(source))
            .expect("object-value mana artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");
        let ability = &loaded.catalog.abilities[0];
        let program = loaded
            .catalog
            .program(ability.programs.resolution.expect("resolution program"))
            .expect("program");

        assert_eq!(
            program
                .parameters
                .iter()
                .map(|parameter| parameter.value_type)
                .collect::<Vec<_>>(),
            [
                vizier_rules::ValueType::Player,
                vizier_rules::ValueType::Object
            ]
        );
    }

    #[test]
    fn room_catalog_version_rejects_the_prior_local_envelope() {
        let artifact = compile_oracle_fixture_artifact(CARDS, &evidence()).expect("artifact");
        let mut old = artifact.clone();
        old[8..10].copy_from_slice(&90_u16.to_le_bytes());
        let catalog = section_headers(&old)
            .into_iter()
            .find(|&header| u16::from_le_bytes([old[header], old[header + 1]]) == 2)
            .expect("catalog section");
        // Envelope 90's local catalog version (204) equals the new official
        // catalog version. Reject the envelope before interpreting that tag.
        old[catalog + 2..catalog + 4].copy_from_slice(&204_u16.to_le_bytes());
        assert!(matches!(
            load_cardpack(&old),
            Err(ArtifactError::UnsupportedArtifactVersion(90))
        ));
    }

    #[test]
    fn ascend_catalog_rejects_prior_local_envelope() {
        let artifact = compile_oracle_fixture_artifact(CARDS, &evidence()).expect("artifact");
        let mut old = artifact.clone();
        old[8..10].copy_from_slice(&91_u16.to_le_bytes());
        let catalog = section_headers(&old)
            .into_iter()
            .find(|&header| u16::from_le_bytes([old[header], old[header + 1]]) == 2)
            .expect("catalog section");
        // Local section 205 collided with the next official section number.
        // Keep refusing that historic envelope before the payload is read.
        old[catalog + 2..catalog + 4].copy_from_slice(&205_u16.to_le_bytes());
        assert!(matches!(
            load_cardpack(&old),
            Err(ArtifactError::UnsupportedArtifactVersion(91))
        ));
    }

    #[test]
    fn elk_catalog_rejects_prior_local_envelope_before_catalog_decode() {
        let artifact = compile_oracle_fixture_artifact(CARDS, &evidence()).expect("artifact");
        let mut old = artifact.clone();
        old[8..10].copy_from_slice(&92_u16.to_le_bytes());
        let catalog = section_headers(&old)
            .into_iter()
            .find(|&header| u16::from_le_bytes([old[header], old[header + 1]]) == 2)
            .expect("catalog section");
        // Envelope 92's local catalog section 206 collides with envelope
        // 93's official section. Reject it before interpreting the section.
        old[catalog + 2..catalog + 4].copy_from_slice(&206_u16.to_le_bytes());
        assert!(matches!(
            load_cardpack(&old),
            Err(ArtifactError::UnsupportedArtifactVersion(92))
        ));
    }

    #[test]
    fn every_section_and_version_component_fails_closed() {
        let artifact = compile_oracle_fixture_artifact(CARDS, &evidence()).expect("artifact");
        assert_eq!(
            artifact_versions(&artifact),
            (108, vec![(1, 161), (2, 219), (3, 86), (4, 172)])
        );
        let mut bad_artifact_version = artifact.clone();
        bad_artifact_version[8] ^= 1;
        assert!(matches!(
            load_cardpack(&bad_artifact_version),
            Err(ArtifactError::UnsupportedArtifactVersion(_))
        ));

        for header in section_headers(&artifact) {
            let mut bad_section_version = artifact.clone();
            bad_section_version[header + 2..header + 4].copy_from_slice(&u16::MAX.to_le_bytes());
            assert!(matches!(
                load_cardpack(&bad_section_version),
                Err(ArtifactError::UnsupportedSectionVersion { .. })
            ));

            // A supported local format tag still cannot relabel official bytes:
            // the section hash binds both its version and its payload.
            let tag = u16::from_le_bytes([artifact[header], artifact[header + 1]]);
            if let Some(version) = match tag {
                2 => Some(220_u16),
                3 => Some(87_u16),
                _ => None,
            } {
                let mut relabeled = artifact.clone();
                relabeled[header + 2..header + 4].copy_from_slice(&version.to_le_bytes());
                assert!(matches!(
                    load_cardpack(&relabeled),
                    Err(ArtifactError::SectionHashMismatch(_))
                ));
            }

            let mut bad_payload = artifact.clone();
            bad_payload[header + 40] ^= 1;
            assert!(matches!(
                load_cardpack(&bad_payload),
                Err(ArtifactError::SectionHashMismatch(_))
            ));
        }
    }

    #[test]
    fn ice_activation_catalog_roundtrips_new_typed_fields() {
        let source = concat!(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000179","name":"Generic Blocked Brawler","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Wolverine","oracle_text":"{R}: This creature gets +2/+0 until end of turn. Activate only during the declare blockers step, only if at least one creature is blocking this creature, and only once each turn.","power":"2","toughness":"2"}"#,
            "\n",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000180","name":"Generic Meek Aegis","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}: Target 1/1 creature gets +1/+2 until end of turn."}"#,
            "\n",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000181","name":"Generic Noting Amulet","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{1}, {T}: Put a charge counter on this artifact. Note the type of mana spent to pay this activation cost. Activate only if there are no charge counters on this artifact.\n{T}, Remove a charge counter from this artifact: Add one mana of this artifact's last noted type."}"#,
            "\n",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000185","name":"Generic Swamp Farmer","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Creature — Orc","oracle_text":"{T}: Target land becomes a Swamp until its controller's next untap step.","power":"2","toughness":"2"}"#,
        );
        let artifact =
            compile_oracle_fixture_artifact(source, &evidence_for(source)).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("loaded artifact");

        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
        assert!(loaded.catalog.abilities.iter().any(|ability| {
            ability.activation.as_ref().is_some_and(|activation| {
                activation.notes_mana_kind_slot == Some(0)
                    || activation.conditions.iter().any(|condition| {
                        condition.value == ActivationConditionValue::SourceIsBlocked
                    })
            })
        }));
        assert!(loaded.catalog.abilities.iter().any(|ability| {
            ability.targets.iter().any(|target| {
                target.predicate
                    == TargetPredicate::ObjectMatching {
                        domain: vizier_content_magic::TargetObjectDomain::Permanent,
                        predicate: vizier_rules::ObjectPredicate::All(vec![
                            vizier_rules::ObjectPredicate::CardTypes(
                                PermanentType::Creature.runtime_bit(),
                            ),
                            vizier_rules::ObjectPredicate::Compare {
                                number: vizier_rules::ObjectNumber::Power,
                                comparison: vizier_rules::IntegerComparison::Equal,
                                value: 1,
                            },
                            vizier_rules::ObjectPredicate::Compare {
                                number: vizier_rules::ObjectNumber::Toughness,
                                comparison: vizier_rules::IntegerComparison::Equal,
                                value: 1,
                            },
                        ]),
                        inputs: vec![],
                    }
            })
        }));
        assert!(loaded.catalog.abilities.iter().any(|ability| {
            ability.programs.continuous.iter().any(|program| {
                matches!(
                    loaded
                        .catalog
                        .program(*program)
                        .map(decode_static_operation),
                    Some(Ok(StaticOperation::SetCapturedBasicLandType {
                        until_controller_untap: true,
                        ..
                    }))
                )
            })
        }));

        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000f01","name":"Generic Storage Land","layout":"normal","type_line":"Land","oracle_text":"{T}, Remove any number of storage counters from this land: Add {G} for each storage counter removed this way.","produced_mana":["G"]}"#;
        let artifact = compile_oracle_fixture_artifact(source, &evidence_for(source)).unwrap();
        let loaded = load_cardpack(&artifact).unwrap();
        assert_eq!(
            loaded.catalog.abilities[0]
                .activation_time_source_counter_payment()
                .map(|(counter, _)| counter),
            Some(CounterKind::Storage),
        );
        assert_eq!(encode_cardpack(&loaded).unwrap(), artifact);
    }

    include!("artifact_target_conjunction_tests.rs");
}
