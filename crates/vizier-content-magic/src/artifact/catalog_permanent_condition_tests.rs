use super::*;

#[test]
fn permanent_conditions_round_trip_and_reject_invalid_value_tags() {
    two_color_permanent_conditions_round_trip_with_the_new_color_tag();
    super::attached_controller_tests::attached_object_controller_has_a_stable_round_trip_tag_and_unknown_tags_are_refused();
    super::attached_aura_tests::attached_other_aura_condition_round_trips_with_its_own_tag();
    super::fateful_hour_tests::life_threshold_roundtrip_preserves_value_and_negation_and_refuses_unknown_tag();
    super::storied_tests::story_condition_round_trips_and_rejects_permanent_predicates();
    super::hellbent_tests::hand_empty_condition_round_trips_and_refuses_invalid_predicates_and_tags(
    );
    super::metalcraft_tests::counted_permanent_conditions_round_trip_with_colors_and_distinct_thresholds();
    super::max_speed_tests::max_speed_condition_round_trips_with_a_distinct_tag();
    super::ascend_tests::blessing_condition_round_trips_and_rejects_permanent_predicates();
    super::descend_tests::descend_counts_round_trip_with_distinct_tags_and_reject_bad_predicates();
    super::delirium_tests::graveyard_card_type_threshold_round_trips_and_rejects_permanent_predicates();
    super::station_tests::conditional_station_axes_are_admitted_and_malformed_guards_refused();
    color_alternatives_round_trip_and_reject_invalid_masks();
    let condition = PermanentSetCondition {
        quantifier: crate::PermanentSetQuantifier::AnyPermanent,
        negated: true,
        predicate: PermanentSetPredicate {
            controller: Some(PermanentSetController::SourceChosenPlayer { slot: 2 }),
            color: Some(PermanentSetColor::SourceChosenColor { slot: 3 }),
            nontoken: true,
            exclude_source: true,
            ..PermanentSetPredicate::default()
        },
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &condition).expect("encode");
    let bytes = encoder.finish();
    let mut expected = vec![1];
    expected.extend([0; 16]); // Four empty registry-ID lists.
    expected.extend([1, 2, 2, 0, 1, 2, 3, 0, 1, 0, 1]);
    assert_eq!(
        bytes, expected,
        "catalog 187 predicate field order and tags"
    );
    let mut decoder = Decoder::new(&bytes).expect("decoder");
    assert_eq!(decode(&mut decoder, true).expect("decode"), condition);
    decoder.finish().expect("consumed complete condition");
    for (index, value) in [(18, 99), (22, 99), (19, 16), (23, 16), (0, 12)] {
        let mut invalid = bytes.clone();
        invalid[index] = value;
        assert!(decode(&mut Decoder::new(&invalid).expect("decoder"), true).is_err());
    }
    for scope in [
        SourceControllerTurnScope::ActivePlayer,
        SourceControllerTurnScope::NonActivePlayer,
    ] {
        let mut scoped = condition.clone();
        scoped.predicate.source_controller_turn = Some(scope);
        let mut encoder = Encoder::default();
        encode(&mut encoder, &scoped).expect("encode turn scope");
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).expect("decoder");
        assert_eq!(
            decode(&mut decoder, true).expect("decode turn scope"),
            scoped
        );
        decoder.finish().expect("consumed complete condition");
    }
    let supertype_condition = PermanentSetCondition {
        quantifier: crate::PermanentSetQuantifier::AnyPermanent,
        negated: false,
        predicate: PermanentSetPredicate {
            card_types: vec![crate::CardTypeId::from_index(2)],
            required_supertypes: vec![crate::SupertypeId::from_index(3)],
            ..PermanentSetPredicate::default()
        },
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &supertype_condition).expect("encode supertype condition");
    let bytes = encoder.finish();
    assert_eq!(
        bytes[0], 0,
        "the catalog-level codec marker carries the supertype field version"
    );
    let mut decoder = Decoder::new(&bytes).expect("decoder");
    assert_eq!(
        decode(&mut decoder, true).expect("decode supertype condition"),
        supertype_condition
    );
    decoder.finish().expect("consumed complete condition");
    let attached = PermanentSetCondition {
        quantifier: crate::PermanentSetQuantifier::AnyPermanent,
        negated: false,
        predicate: PermanentSetPredicate {
            attached_basic_land_type: Some(crate::BasicLandType::Mountain),
            ..PermanentSetPredicate::default()
        },
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &attached).expect("encode attached-land condition");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("decoder");
    assert_eq!(
        decode(&mut decoder, true).expect("decode attached-land condition"),
        attached
    );
    decoder.finish().expect("consumed complete condition");
    let mut malformed_attached = attached;
    malformed_attached.negated = true;
    let mut encoder = Encoder::default();
    encode(&mut encoder, &malformed_attached).expect("encode malformed attached condition");
    assert!(decode(&mut Decoder::new(&encoder.finish()).expect("decoder"), true).is_err());
    let mut colorless = condition;
    colorless.predicate.color = Some(PermanentSetColor::Constant(ManaColor::Colorless));
    let mut encoder = Encoder::default();
    encode(&mut encoder, &colorless).expect("encode malformed color");
    assert!(decode(&mut Decoder::new(&encoder.finish()).expect("decoder"), true).is_err());

    let opponent_condition = PermanentSetCondition {
        quantifier: crate::PermanentSetQuantifier::AnyPermanent,
        negated: false,
        predicate: PermanentSetPredicate {
            controller: Some(PermanentSetController::OpponentOfSourceController),
            ..PermanentSetPredicate::default()
        },
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &opponent_condition).expect("encode opponent condition");
    let bytes = encoder.finish();
    assert_eq!(bytes[17..=18], [1, 3], "present option and stable tag");
    let mut decoder = Decoder::new(&bytes).expect("decoder");
    assert_eq!(
        decode(&mut decoder, true).expect("decode opponent condition"),
        opponent_condition
    );
    decoder.finish().expect("consumed complete condition");
}

fn two_color_permanent_conditions_round_trip_with_the_new_color_tag() {
    let condition = PermanentSetCondition {
        quantifier: crate::PermanentSetQuantifier::AnyPermanent,
        negated: false,
        predicate: PermanentSetPredicate {
            controller: Some(PermanentSetController::SourceController),
            color: Some(PermanentSetColor::AnyOfTwo(
                ManaColor::Black,
                ManaColor::Green,
            )),
            ..PermanentSetPredicate::default()
        },
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &condition).expect("encode two-color condition");
    let bytes = encoder.finish();
    assert_eq!(bytes[20], 21, "stable any-of-two color tag");
    let mut decoder = Decoder::new(&bytes).expect("decoder");
    assert_eq!(
        decode(&mut decoder, true).expect("decode two-color condition"),
        condition
    );
    decoder.finish().expect("consumed complete condition");
    let mut counted = condition.clone();
    counted.quantifier = crate::PermanentSetQuantifier::CountAtLeast(1);
    let mut encoder = Encoder::default();
    encode(&mut encoder, &counted).expect("encode counted two-color condition");
    let counted_bytes = encoder.finish();
    let mut decoder = Decoder::new(&counted_bytes).expect("counted decoder");
    assert_eq!(
        decode(&mut decoder, true).expect("decode counted two-color condition"),
        counted
    );
    decoder
        .finish()
        .expect("consumed complete counted condition");

    for (index, value) in [(20, 255), (21, 255), (22, bytes[21])] {
        let mut invalid = bytes.clone();
        invalid[index] = value;
        assert!(decode(&mut Decoder::new(&invalid).expect("decoder"), true).is_err());
    }
    let mut unsupported = condition.clone();
    unsupported.quantifier = crate::PermanentSetQuantifier::UniqueMostCommonColor;
    assert!(validate_condition_values(&unsupported).is_err());

    for colors in [
        (ManaColor::Black, ManaColor::Black),
        (ManaColor::Colorless, ManaColor::Green),
    ] {
        let mut malformed = condition.clone();
        malformed.predicate.color = Some(PermanentSetColor::AnyOfTwo(colors.0, colors.1));
        let mut encoder = Encoder::default();
        assert!(encode(&mut encoder, &malformed).is_err());
    }
}

#[test]
fn linked_permanent_conditions_reject_wrong_domains_lanes_and_registry_ids() {
    let pack = crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .expect("supported pack");
    let catalog = &pack.catalog;
    let (ability, contribution) = catalog
        .abilities
        .iter()
        .find_map(|ability| {
            ability
                .static_contributions
                .iter()
                .find(|value| value.condition.is_some())
                .map(|value| (ability, value))
        })
        .expect("conditional static consumer");
    static_selector_color_negation_round_trips(contribution);
    validate_static(catalog, ability, contribution).expect("valid guard");
    for predicate in [
        PermanentSetPredicate {
            color: Some(PermanentSetColor::SourceChosenColor { slot: 15 }),
            ..PermanentSetPredicate::default()
        },
        PermanentSetPredicate {
            controller: Some(PermanentSetController::SourceChosenPlayer { slot: 15 }),
            ..PermanentSetPredicate::default()
        },
        PermanentSetPredicate {
            card_types: vec![crate::CardTypeId::from_index(u32::MAX)],
            ..PermanentSetPredicate::default()
        },
        PermanentSetPredicate {
            required_supertypes: vec![crate::SupertypeId::from_index(u32::MAX)],
            ..PermanentSetPredicate::default()
        },
        PermanentSetPredicate {
            required_subtypes: vec![crate::SubtypeId::from_index(0); 2],
            ..PermanentSetPredicate::default()
        },
    ] {
        let mut invalid = contribution.clone();
        invalid.condition = Some(PermanentSetCondition {
            quantifier: crate::PermanentSetQuantifier::AnyPermanent,
            predicate,
            negated: false,
        });
        assert_eq!(
            validate_static(catalog, ability, &invalid),
            Err(ArtifactError::InvalidReference)
        );
    }
    let mut invalid = ability.clone();
    invalid.kind = crate::AbilityKind::Activated;
    assert_eq!(
        validate_static(catalog, &invalid, contribution),
        Err(ArtifactError::InvalidReference)
    );
    let (ability, trigger) = catalog
        .abilities
        .iter()
        .find_map(|ability| {
            ability
                .trigger
                .as_ref()
                .filter(|trigger| {
                    matches!(
                        trigger.observation_condition,
                        Some(crate::TriggerObservationCondition::PermanentSet(_))
                    )
                })
                .map(|trigger| (ability, trigger))
        })
        .expect("state condition consumer");
    validate_trigger(catalog, ability, trigger).expect("valid observation");
    let mut invalid = trigger.clone();
    invalid.step = Some(crate::TriggerStep::Upkeep);
    assert_eq!(
        validate_trigger(catalog, ability, &invalid),
        Err(ArtifactError::InvalidReference)
    );
    invalid = trigger.clone();
    invalid.condition_program = ability.programs.resolution;
    assert_eq!(
        validate_trigger(catalog, ability, &invalid),
        Err(ArtifactError::InvalidReference)
    );
}

fn static_selector_color_negation_round_trips(contribution: &StaticContribution) {
    let mut expected = contribution.clone();
    expected.selector.color = Some(ManaColor::Black);
    expected.selector.color_negated = true;

    let mut encoder = Encoder::default();
    super::super::values::encode_static_contribution(&mut encoder, &expected, false)
        .expect("encode static contribution");
    let bytes = encoder.finish();
    let mut old_selector = expected.clone();
    old_selector.selector.color_negated = false;
    let mut encoder = Encoder::default();
    super::super::values::encode_static_contribution(&mut encoder, &old_selector, false)
        .expect("encode existing color selector");
    let old_bytes = encoder.finish();
    let differing = bytes
        .iter()
        .zip(&old_bytes)
        .enumerate()
        .filter_map(|(index, (new, old))| (new != old).then_some(index))
        .collect::<Vec<_>>();
    assert_eq!(differing.len(), 1, "negation changes only the color tag");
    let color_index = differing[0];
    assert_eq!(
        old_bytes[color_index],
        super::super::values::mana_color_tag(ManaColor::Black)
    );
    assert_eq!(bytes[color_index], old_bytes[color_index] + 6);
    let mut decoder = Decoder::new(&bytes).expect("decoder");
    let round_trip = super::super::values::decode_static_contribution(&mut decoder, true, false)
        .expect("decode static contribution");
    assert_eq!(round_trip.selector.color, Some(ManaColor::Black));
    assert!(round_trip.selector.color_negated);
    decoder.finish().expect("consumed static contribution");
    let mut unknown = bytes;
    unknown[color_index] = 13;
    assert!(
        super::super::values::decode_static_contribution(
            &mut Decoder::new(&unknown).expect("decoder"),
            true,
            false
        )
        .is_err()
    );
}

#[test]
fn static_selector_supertype_and_negated_color_round_trip_together() {
    let pack = crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .expect("supported pack");
    let mut catalog = pack.catalog.clone();
    let contribution = catalog
        .abilities
        .iter_mut()
        .flat_map(|ability| &mut ability.static_contributions)
        .next()
        .expect("static contribution");
    contribution.selector.supertype = Some(crate::SupertypeId::from_index(0));
    contribution.selector.color = Some(ManaColor::Black);
    contribution.selector.color_negated = true;
    let expected = contribution.clone();
    for face in &mut catalog.faces {
        face.kicker_cost = None;
        face.flashback_cost = None;
        face.suspend = None;
        face.madness_cost = None;
        face.bestow_cost = None;
        face.buyback = None;
        face.evoke_cost = None;
        face.evoke_additional_costs.clear();
        face.mutate = None;
    }

    let mut encoder = Encoder::default();
    assert_eq!(
        super::super::static_selector_version::encode_marker(&mut encoder, &catalog),
        (true, false, false, false, false, false, false, false, false)
    );
    let marker = encoder.finish();
    assert_eq!(marker, 0xCA7A_019Au32.to_le_bytes());
    let mut decoder = Decoder::new(&marker).expect("marker decoder");
    assert_eq!(
        super::super::static_selector_version::decode_marker(&mut decoder, &marker)
            .expect("new marker"),
        (
            true, true, false, false, false, false, false, false, false, false
        )
    );

    let mut encoder = Encoder::default();
    super::super::values::encode_static_contribution(&mut encoder, &expected, true)
        .expect("encode both selector fields");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("contribution decoder");
    assert_eq!(
        super::super::values::decode_static_contribution(&mut decoder, true, true)
            .expect("decode both selector fields"),
        expected
    );
    decoder.finish().expect("all fields consumed");
}

#[test]
fn bestow_and_madness_catalog_markers_keep_distinct_costs() {
    let pack = crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .expect("supported pack");
    for bestow in [false, true] {
        let mut catalog = pack.catalog.clone();
        for face in &mut catalog.faces {
            // Isolate bestow/madness from the other casting and keyword-position extensions.
            face.keyword_ordinals.clear();
            let card = &catalog.cards[face.card.index() as usize];
            if card.layout == crate::Layout::Adventure {
                // Per-face Adventure keywords otherwise prepend their own marker.
                face.keywords = card.keywords.clone();
            }
            face.sneak_cost = None;
            face.disturb_cost = None;
            face.converted_cast_cost = None;
            face.converted_cast_ordinal = None;
            face.mayhem = None;
            face.freerunning_cost = None;
            face.prowl_cost = None;
            face.spectacle_cost = None;
            face.freerunning_ordinal = None;
            face.prowl_ordinal = None;
            face.spectacle_ordinal = None;
            face.splice.clear();
            face.gift = None;
            face.escape = None;
            face.graveyard_discard_permission = false;
            face.bestow_cost = None;
            face.buyback = None;
            face.madness_cost = None;
            face.harmonize_cost = None;
            face.miracle_cost = None;
            face.evoke_cost = None;
            face.evoke_additional_costs.clear();
            face.mutate = None;
        }
        let face = &mut catalog.faces[0];
        face.madness_cost = Some(face.mana_cost);
        if bestow {
            face.bestow_cost = Some(face.mana_cost);
        }
        let bytes = super::super::encode(&catalog, false).expect("encode costs");
        let base_bytes = super::super::encode_base(&catalog, false).expect("encode inner costs");
        let marker = u32::from_le_bytes(base_bytes[..4].try_into().unwrap());
        assert_eq!(marker, if bestow { 0xCA7A_01A3 } else { 0xCA7A_01A2 });
        let decoded = super::super::decode(&bytes, false).expect("decode costs");
        assert_eq!(decoded, catalog);
        let mut invalid = base_bytes;
        invalid[4] |= 0x80;
        assert!(super::super::decode_base(&invalid, false).is_err());
    }
}

fn color_alternatives_round_trip_and_reject_invalid_masks() {
    for (first, second) in [
        (ManaColor::White, ManaColor::Blue),
        (ManaColor::White, ManaColor::Black),
        (ManaColor::White, ManaColor::Green),
        (ManaColor::Red, ManaColor::Green),
    ] {
        for quantifier in [
            PermanentSetQuantifier::AnyPermanent,
            PermanentSetQuantifier::CountAtLeast(2),
        ] {
            let condition = PermanentSetCondition {
                quantifier,
                negated: false,
                predicate: PermanentSetPredicate {
                    color: Some(PermanentSetColor::AnyOfTwo(first, second)),
                    ..PermanentSetPredicate::default()
                },
            };
            let mut encoder = Encoder::default();
            encode(&mut encoder, &condition).unwrap();
            let bytes = encoder.finish();
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode(&mut decoder, true).unwrap(), condition);
            decoder.finish().unwrap();
        }
    }
    for pair in [[0, 1], [1, 1], [32, 1], [255, 1]] {
        assert!(color_codec::decode_any_of_two(&mut Decoder::new(&pair).unwrap()).is_err());
    }
}
