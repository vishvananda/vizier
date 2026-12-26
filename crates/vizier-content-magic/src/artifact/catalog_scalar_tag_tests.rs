use super::*;

#[test]
fn activation_authority_tags_round_trip() {
    super::super::tags::life_gain_tests::life_gain_event_has_a_distinct_round_trip_tag();
    super::super::values::class::tests::class_metadata_round_trips();
    for authority in [
        crate::ActivationAuthority::Controller,
        crate::ActivationAuthority::SourceOwner,
        crate::ActivationAuthority::AnyPlayer,
    ] {
        assert_eq!(
            decode_activation_authority(activation_authority_tag(authority))
                .expect("activation authority tag"),
            authority
        );
    }
    assert!(decode_activation_authority(0).is_err());
    for timing in [
        crate::ActivationTiming::Any,
        crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true),
        crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, false),
        crate::ActivationTiming::ControllerTurn,
        crate::ActivationTiming::Sorcery,
        crate::ActivationTiming::BeforeAttackers,
        crate::ActivationTiming::ActivatorTurnBeforeAttackers,
        crate::ActivationTiming::OpponentTurnBeforeAttackers,
        crate::ActivationTiming::Combat,
        crate::ActivationTiming::ContinuouslyControlledSinceTurnStart,
        crate::ActivationTiming::Instant,
    ] {
        assert_timing_round_trip(timing);
    }
    assert_eq!(
        assert_timing_round_trip(ActivationTiming::ActivatorTurnBeforeAttackers),
        [11]
    );
    for step in [
        TriggerStep::Upkeep,
        TriggerStep::Draw,
        TriggerStep::BeginningOfCombat,
        TriggerStep::EndOfCombat,
        TriggerStep::End,
    ] {
        for on_activators_turn in [false, true] {
            let timing = ActivationTiming::during_step(step, on_activators_turn);
            let bytes = assert_timing_round_trip(timing);
            if step == TriggerStep::Upkeep {
                assert_eq!(bytes, [if on_activators_turn { 2 } else { 7 }]);
            } else {
                assert_eq!(bytes, [9, step.tag(), u8::from(on_activators_turn)]);
            }
        }
    }
    for bytes in [
        &[][..],
        &[0],
        &[13],
        &[255],
        &[9],
        &[9, 4],
        &[9, 0, 0],
        &[9, 4, 2],
        &[9, 1, 0],
        &[9, 1, 1],
    ] {
        let mut decoder = Decoder::new(bytes).expect("bounded input");
        assert!(
            activation_timing::decode(&mut decoder).is_err(),
            "{bytes:?}"
        );
    }
    for counter in [
        crate::CounterKind::PlusOnePlusOne,
        crate::CounterKind::PlusOnePlusZero,
        crate::CounterKind::MinusOneMinusOne,
        crate::CounterKind::MinusZeroMinusOne,
        crate::CounterKind::Corpse,
        crate::CounterKind::Vitality,
        crate::CounterKind::Doom,
        crate::CounterKind::Wind,
        crate::CounterKind::Age,
        crate::CounterKind::Music,
        crate::CounterKind::Time,
        crate::CounterKind::Sleight,
        crate::CounterKind::Healing,
        crate::CounterKind::Spore,
        crate::CounterKind::Credit,
        crate::CounterKind::Javelin,
        crate::CounterKind::Mire,
    ] {
        assert_eq!(
            decode_counter_kind(counter_kind_tag(counter)).expect("counter kind tag"),
            counter
        );
    }
    assert_eq!(counter_kind_tag(crate::CounterKind::Spore), 22);
    assert_eq!(counter_kind_tag(crate::CounterKind::PlusTwoPlusZero), 23);
    assert_eq!(counter_kind_tag(crate::CounterKind::PlusZeroPlusTwo), 24);
    assert_eq!(counter_kind_tag(crate::CounterKind::Credit), 25);
    assert_eq!(counter_kind_tag(crate::CounterKind::Javelin), 26);
    assert_eq!(counter_kind_tag(crate::CounterKind::Carrion), 32);
    crate::model::assert_counter_kind_runtime_tags();
    assert_tapped_creature_controller_target_round_trip();
    assert_snow_land_target_round_trip();
}

fn assert_tapped_creature_controller_target_round_trip() {
    let predicate = TargetPredicate::TappedCreatureControlledBy(
        crate::TargetControllerRelation::OpponentOfSourceController,
    );
    let mut encoder = Encoder::default();
    super::super::values::encode_target_predicate(&mut encoder, &predicate)
        .expect("encode target predicate");
    let bytes = encoder.finish();
    assert_eq!(bytes, [50, 3]);

    let mut decoder = Decoder::new(&bytes).expect("target predicate bytes");
    assert_eq!(
        super::super::values::decode_target_predicate(&mut decoder)
            .expect("decode target predicate"),
        predicate
    );
    decoder.finish().expect("complete target predicate");
}

fn assert_snow_land_target_round_trip() {
    let predicate = TargetPredicate::SnowLand;
    let mut encoder = Encoder::default();
    super::super::values::encode_target_predicate(&mut encoder, &predicate)
        .expect("encode snow-land target predicate");
    let bytes = encoder.finish();
    assert_eq!(bytes, [65]);

    let mut decoder = Decoder::new(&bytes).expect("snow-land target predicate bytes");
    assert_eq!(
        super::super::values::decode_target_predicate(&mut decoder)
            .expect("decode snow-land target predicate"),
        predicate
    );
    decoder
        .finish()
        .expect("complete snow-land target predicate");
}

fn assert_timing_round_trip(timing: ActivationTiming) -> Vec<u8> {
    let mut encoder = Encoder::default();
    activation_timing::encode(&mut encoder, timing);
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("bounded timing");
    assert_eq!(
        activation_timing::decode(&mut decoder).expect("timing"),
        timing
    );
    decoder.finish().expect("complete timing");
    bytes
}

#[test]
fn face_down_and_spell_subtype_targets_keep_distinct_tags() {
    for (predicate, tag) in [
        (
            TargetPredicate::SpellSubtypes(vec![crate::SubtypeId::from_index(7)]),
            82,
        ),
        (TargetPredicate::FaceDownCreature, 83),
        (TargetPredicate::CreatureWithAttachedAura, 84),
        (TargetPredicate::NonCommanderCreature, 85),
        (TargetPredicate::CapturedDamageRecipientCreature, 86),
        (TargetPredicate::Historic, 87),
    ] {
        let mut encoder = Encoder::default();
        super::super::values::encode_target_predicate(&mut encoder, &predicate).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes[0], tag);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(
            super::super::values::decode_target_predicate(&mut decoder).unwrap(),
            predicate
        );
        decoder.finish().unwrap();
    }
    let mut decoder = Decoder::new(&[89]).unwrap();
    assert!(super::super::values::decode_target_predicate(&mut decoder).is_err());
}

#[test]
fn counter_qualified_numeric_target_roundtrips_and_rejects_unknown_counter() {
    let predicate = TargetPredicate::ObjectNumericComparison(crate::TargetNumericComparison {
        role: crate::TargetObjectRole::Permanent,
        required_types: Vec::new(),
        value: crate::TargetNumericValue::Counter(crate::CounterKind::PlusOnePlusOne),
        comparison: crate::TargetComparison::GreaterThanOrEqual,
        operand: crate::NumberExpr::Constant(1),
    });
    let mut encoder = Encoder::default();
    super::super::values::encode_target_predicate(&mut encoder, &predicate).unwrap();
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::values::decode_target_predicate(&mut decoder).unwrap(),
        predicate
    );
    decoder.finish().unwrap();
    let mut unknown = bytes;
    let marker = [3, counter_kind_tag(crate::CounterKind::PlusOnePlusOne), 4];
    let index = unknown
        .windows(marker.len())
        .position(|part| part == marker)
        .unwrap();
    unknown[index + 1] = 255;
    let mut decoder = Decoder::new(&unknown).unwrap();
    assert!(super::super::values::decode_target_predicate(&mut decoder).is_err());
    unknown[index] = 255;
    let mut decoder = Decoder::new(&unknown).unwrap();
    assert!(super::super::values::decode_target_predicate(&mut decoder).is_err());
}

#[test]
fn entry_history_target_has_an_additive_checked_tag() {
    for tokens_only in [false, true] {
        let predicate = TargetPredicate::PermanentEnteredThisTurn {
            card_types: vec![crate::CardTypeId::from_index(7)],
            tokens_only,
        };
        let mut encoder = Encoder::default();
        super::super::values::encode_target_predicate(&mut encoder, &predicate).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes[0], 93); // Provisional until the catalog release.
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(
            super::super::values::decode_target_predicate(&mut decoder).unwrap(),
            predicate
        );
        decoder.finish().unwrap();
        for length in 1..bytes.len() {
            if let Ok(mut truncated) = Decoder::new(&bytes[..length]) {
                assert!(super::super::values::decode_target_predicate(&mut truncated).is_err());
            }
        }
        let mut invalid_bool = bytes.clone();
        *invalid_bool.last_mut().unwrap() = 2;
        let mut decoder = Decoder::new(&invalid_bool).unwrap();
        assert!(super::super::values::decode_target_predicate(&mut decoder).is_err());
    }
    let mut decoder = Decoder::new(&[94]).unwrap();
    assert!(super::super::values::decode_target_predicate(&mut decoder).is_err());
}
