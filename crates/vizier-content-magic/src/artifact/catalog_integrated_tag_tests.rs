use super::super::{ArtifactError, Decoder, Encoder};
use crate::{
    AdditionalCostDefinition, CardTypeId, PermanentType, TargetPredicate, TriggerEventKind,
};

#[test]
fn saga_chapter_keeps_life_gain_and_class_operand_tags_distinct() {
    super::super::values::source_counter_counts_have_a_distinct_stable_tag();
    super::super::values::trigger_observation::tests::draw_ordinal_has_a_distinct_tag_and_unknown_tags_are_refused();
    let events = [
        TriggerEventKind::LifeGain,
        TriggerEventKind::SagaChapter(3),
        TriggerEventKind::ClassLevel(17),
        TriggerEventKind::DrawCard,
    ];
    let mut encoder = Encoder::default();
    for event in events {
        super::super::values::class::encode_class_event(&mut encoder, event);
    }
    let bytes = encoder.finish();
    assert_eq!(bytes, [24, 25, 3, 0, 0, 0, 19, 17, 0, 0, 0, 20]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    for event in events {
        assert_eq!(
            super::super::values::class::decode_class_event(&mut decoder).unwrap(),
            event
        );
        assert_eq!(super::super::trigger_event_tag(event), event.tag());
    }
    decoder.finish().unwrap();
    assert_eq!(
        super::super::decode_trigger_event(26).unwrap(),
        TriggerEventKind::DungeonRoomEntered(crate::dungeon::DungeonRoomId(0))
    );
    assert_eq!(
        super::super::decode_trigger_event(27).unwrap(),
        TriggerEventKind::EvidenceCollected
    );
    assert_eq!(
        super::super::decode_trigger_event(31).unwrap(),
        TriggerEventKind::EnlistedAsAttacker
    );
    assert_eq!(
        super::super::decode_trigger_event(41).unwrap(),
        TriggerEventKind::CountersPlaced(crate::CounterKind::Time)
    );
    assert!(super::super::decode_trigger_event(200).is_err());
    for &counter in crate::CounterKind::ALL {
        let event = TriggerEventKind::LastCounterRemoved(counter);
        let mut encoder = Encoder::default();
        super::super::values::class::encode_class_event(&mut encoder, event);
        let bytes = encoder.finish();
        assert_eq!(bytes, [28, counter.tag()]);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(
            super::super::values::class::decode_class_event(&mut decoder).unwrap(),
            event
        );
        decoder.finish().unwrap();
        assert_eq!(super::super::trigger_event_tag(event), event.tag());
    }
    assert!(
        super::super::values::class::decode_class_event(&mut Decoder::new(&[28, 255]).unwrap())
            .is_err()
    );
}

#[test]
fn typed_discard_keeps_graveyard_exile_and_power_cost_tags_distinct() {
    super::super::additional_cost::payment::tests::ordinary_exile_and_gain_append_tags_preserving_existing_other_exile();
    super::super::evidence_cost::tests::evidence_cost_appends_its_tag_and_refuses_malformed_operands();
    super::super::paid_flash::tests::mana_flash_uses_a_distinct_tag_and_preserves_unknown_refusal();
    sacrifice_or_pay_cost_uses_its_own_stable_tag_and_round_trips();
    let costs = [
        AdditionalCostDefinition::ExileCardsFromYourGraveyard {
            card_types: Vec::new(),
            count: 2,
            exclude_source: true,
        },
        AdditionalCostDefinition::DiscardPermanentsOfType {
            count: 2,
            permanent_type: PermanentType::Artifact,
        },
        AdditionalCostDefinition::ReturnUnblockedAttacker,
        AdditionalCostDefinition::ExileXCardsFromYourGraveyard,
        AdditionalCostDefinition::ForecastReveal {
            creature_word: false,
        },
        AdditionalCostDefinition::ForecastReveal {
            creature_word: true,
        },
        AdditionalCostDefinition::SacrificeAttachedCreature,
        AdditionalCostDefinition::ExileTopCardOfYourGraveyard,
    ];
    let mut encoder = Encoder::default();
    for cost in &costs {
        super::super::additional_cost::encode(&mut encoder, cost).unwrap();
    }
    let bytes = encoder.finish();
    assert_eq!(
        bytes,
        [
            23,
            2,
            0,
            25,
            2,
            0,
            PermanentType::Artifact.runtime_bit(),
            26,
            31,
            34,
            0,
            34,
            1,
            40,
            42
        ]
    );
    let mut decoder = Decoder::new(&bytes).unwrap();
    for cost in costs {
        assert_eq!(
            super::super::additional_cost::decode(&mut decoder).unwrap(),
            cost
        );
    }
    decoder.finish().unwrap();
    let distributed = AdditionalCostDefinition::RemoveCounters {
        predicate: crate::TargetPredicate::SourceControllerPermanentTypes(vec![
            crate::CardTypeId::from_index(0),
        ]),
        counter: crate::CounterKind::PlusOnePlusOne,
        minimum: 1,
    };
    let mut encoder = Encoder::default();
    super::super::additional_cost::encode(&mut encoder, &distributed).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes[0], 35);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut decoder).unwrap(),
        distributed
    );
    decoder.finish().unwrap();
    assert!(super::super::additional_cost::decode(&mut Decoder::new(&[35]).unwrap()).is_err());
    let craft = AdditionalCostDefinition::CraftMaterials(crate::craft::CraftRecipe {
        materials: vec![crate::craft::CraftMaterial::Any],
        repeat_last: true,
        distinct_creature_types: false,
    });
    let mut encoder = Encoder::default();
    super::super::additional_cost::encode(&mut encoder, &craft).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes[0], 30);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut decoder).unwrap(),
        craft
    );
    decoder.finish().unwrap();
    assert!(super::super::additional_cost::decode(&mut Decoder::new(&[30]).unwrap()).is_err());
    let waterbend = AdditionalCostDefinition::Waterbend(5);
    let mut encoder = Encoder::default();
    super::super::additional_cost::encode(&mut encoder, &waterbend).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes, [33, 5, 0]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut decoder).unwrap(),
        waterbend
    );
    decoder.finish().unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut Decoder::new(&[33]).unwrap()),
        Err(ArtifactError::Truncated)
    );
    assert_eq!(
        super::super::additional_cost::decode(&mut Decoder::new(&[36]).unwrap()),
        Err(ArtifactError::Truncated)
    );
    assert_eq!(
        super::super::additional_cost::decode(&mut Decoder::new(&[37]).unwrap()),
        Err(ArtifactError::Truncated)
    );
    let evidence = AdditionalCostDefinition::CollectEvidence(crate::EvidenceRequirement::Fixed(4));
    let mut encoder = Encoder::default();
    super::super::additional_cost::encode(&mut encoder, &evidence).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes, [39, 1, 4, 0]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut decoder).unwrap(),
        evidence
    );
    decoder.finish().unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut Decoder::new(&[39]).unwrap()),
        Err(ArtifactError::Truncated)
    );
    assert!(matches!(
        super::super::additional_cost::decode(&mut Decoder::new(&[255]).unwrap()),
        Err(ArtifactError::UnknownTag { .. })
    ));
}

#[test]
fn blight_keeps_existing_power_and_sneak_cost_tags_distinct() {
    let costs = [
        AdditionalCostDefinition::TapCreaturesTotalPower {
            minimum_power: 2,
            exclude_source: true,
        },
        AdditionalCostDefinition::ReturnUnblockedAttacker,
        AdditionalCostDefinition::Blight(2),
    ];
    let mut encoder = Encoder::default();
    for cost in &costs {
        super::super::additional_cost::encode(&mut encoder, cost).unwrap();
    }
    let bytes = encoder.finish();
    assert_eq!(bytes, [24, 2, 0, 26, 27, 2, 0]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    for cost in &costs {
        assert_eq!(
            &super::super::additional_cost::decode(&mut decoder).unwrap(),
            cost
        );
    }
    decoder.finish().unwrap();
}

#[test]
fn evidence_tags_preserve_dungeon_and_bargain_meanings() {
    use vizier_rules::RestrictionKind;
    assert_eq!(
        RestrictionKind::SelfSpellCostReductionIfBargained.tag(),
        106
    );
    assert_eq!(RestrictionKind::CollectEvidenceAlternativeCost.tag(), 107);
    for (event, tag) in [
        (
            TriggerEventKind::DungeonRoomEntered(crate::dungeon::DungeonRoomId(7)),
            26,
        ),
        (TriggerEventKind::EnlistedAsAttacker, 31),
        (TriggerEventKind::DayNightChanged, 32),
        (TriggerEventKind::EvidenceCollected, 27),
        (TriggerEventKind::Reflexive, 33),
        (TriggerEventKind::MiracleRevealed, 29),
        (TriggerEventKind::RoomFullyUnlocked, 30),
        (TriggerEventKind::RoomDoorUnlocked, 34),
        (TriggerEventKind::TurnsFaceUp, 35),
        (TriggerEventKind::BecomesMonstrous, 36),
    ] {
        assert_eq!(event.tag(), tag);
        assert_eq!(super::super::trigger_event_tag(event), tag);
        assert_eq!(super::super::decode_trigger_event(tag).unwrap().tag(), tag);
    }
    assert_eq!(
        super::super::decode_trigger_event(41).unwrap(),
        TriggerEventKind::CountersPlaced(crate::CounterKind::Time)
    );
    assert!(super::super::decode_trigger_event(200).is_err());
}

#[test]
fn behold_keeps_bargain_tag_and_operand_boundaries_distinct() {
    let costs = [
        AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken,
        AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(2),
        AdditionalCostDefinition::Behold {
            quality: crate::BeholdQuality::Subtype(crate::SubtypeId::from_index(7)),
            or_pay: Some(2),
            grants_flash: false,
            hand_only: false,
            exiled: false,
        },
        AdditionalCostDefinition::Behold {
            quality: crate::BeholdQuality::Subtype(crate::SubtypeId::from_index(9)),
            or_pay: None,
            grants_flash: true,
            hand_only: false,
            exiled: false,
        },
        AdditionalCostDefinition::Blight(3),
    ];
    let mut encoder = Encoder::default();
    for cost in &costs {
        super::super::additional_cost::encode(&mut encoder, cost).unwrap();
    }
    let bytes = encoder.finish();
    assert_eq!(
        bytes,
        [
            28, 32, 2, 0, 29, 7, 0, 0, 0, 1, 2, 0, 0, 29, 9, 0, 0, 0, 0, 1, 27, 3, 0
        ]
    );
    let mut decoder = Decoder::new(&bytes).unwrap();
    for cost in costs {
        assert_eq!(
            super::super::additional_cost::decode(&mut decoder).unwrap(),
            cost
        );
    }
    decoder.finish().unwrap();
    assert!(super::super::additional_cost::decode(&mut Decoder::new(&[29]).unwrap()).is_err());
}

#[test]
fn merged_cost_tags_preserve_arity_and_counter_identity() {
    let costs = [
        AdditionalCostDefinition::ExileXCardsFromYourGraveyard,
        AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(2),
        AdditionalCostDefinition::Waterbend(5),
    ];
    let mut encoder = Encoder::default();
    for cost in &costs {
        super::super::additional_cost::encode(&mut encoder, cost).unwrap();
    }
    let bytes = encoder.finish();
    assert_eq!(bytes, [31, 32, 2, 0, 33, 5, 0]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    for cost in costs {
        assert_eq!(
            super::super::additional_cost::decode(&mut decoder).unwrap(),
            cost
        );
    }
    decoder.finish().unwrap();
    assert_eq!(crate::CounterKind::Fade.runtime_tag(), 41);
    assert_eq!(crate::CounterKind::Energy.runtime_tag(), 42);
    assert_eq!(crate::TriggerCapture::TimesKicked.tag(), 10);
    assert_eq!(crate::TriggerCapture::SourceCastFromHand.tag(), 12);
}

fn sacrifice_or_pay_cost_uses_its_own_stable_tag_and_round_trips() {
    let cost = AdditionalCostDefinition::SacrificePermanentOrPay {
        predicate: TargetPredicate::PermanentTypes(vec![
            CardTypeId::from_index(3),
            CardTypeId::from_index(8),
        ]),
        amount: 2,
    };
    let mut encoder = Encoder::default();
    super::super::additional_cost::encode(&mut encoder, &cost).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes[0], 36);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut decoder).unwrap(),
        cost
    );
    decoder.finish().unwrap();
}

#[test]
fn integrated_squad_and_vivid_tags_preserve_existing_meanings() {
    use crate::{
        CharacteristicCount, ManaColor, NumberExpr, NumberQuery, SquadCost, TriggerCapture,
    };
    let numbers = [
        NumberExpr::Extension(NumberQuery::ControllerAttackingCreatureCount),
        NumberExpr::Extension(NumberQuery::ControlledColoredCreaturesCount(
            ManaColor::Blue,
        )),
        NumberExpr::Extension(NumberQuery::ControlledPermanentColorCount),
        NumberExpr::Extension(NumberQuery::ControlledCreatureCount),
    ];
    let mut encoder = Encoder::default();
    for number in &numbers {
        super::super::values::encode_number(&mut encoder, number, 0).unwrap();
    }
    let bytes = encoder.finish();
    assert_eq!(bytes, [7, 8, ManaColor::Blue.runtime_bit(), 9, 15]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    for number in numbers {
        assert_eq!(
            super::super::values::decode_number(&mut decoder, 0).unwrap(),
            number
        );
    }
    decoder.finish().unwrap();
    assert_eq!(TriggerCapture::SourceCastFromHand.tag(), 12);
    assert_eq!(TriggerCapture::ZoneChangePredecessor.tag(), 13);
    assert_eq!(
        TriggerCapture::SquadPayments(SquadCost::Mana(crate::CostExprId::from_index(0))).tag(),
        14
    );
    assert_eq!(
        TriggerCapture::SquadPayments(SquadCost::ExileGraveyard(4)).tag(),
        15
    );
    assert_eq!(
        CharacteristicCount::from_runtime_tag(25),
        Some(CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards)
    );
    assert_eq!(
        CharacteristicCount::from_runtime_tag(26),
        Some(CharacteristicCount::SourceControllerColors)
    );
    assert_eq!(
        CharacteristicCount::from_runtime_tag(33),
        Some(CharacteristicCount::SourceControllerCreatures)
    );
    assert_eq!(
        CharacteristicCount::from_runtime_tag(52),
        Some(CharacteristicCount::SourceControllerEnchantments)
    );
    assert_eq!(
        CharacteristicCount::from_runtime_tag(53),
        Some(CharacteristicCount::AllGraveyardCardTypes)
    );
    assert_eq!(
        CharacteristicCount::from_runtime_tag(58),
        Some(CharacteristicCount::OtherCreaturesSharingCreatureType)
    );
    assert_eq!(
        CharacteristicCount::from_runtime_tag(59),
        Some(CharacteristicCount::OtherControlledCreaturesSharingName)
    );
    assert_eq!(
        CharacteristicCount::from_runtime_tag(60),
        Some(CharacteristicCount::AttachedEquipment)
    );
    assert_eq!(CharacteristicCount::from_runtime_tag(62), None);
}

#[test]
fn merged_aura_payment_tags_preserve_main_costs_and_refuse_unknown_tags() {
    let costs = [
        (
            AdditionalCostDefinition::CollectEvidence(crate::EvidenceRequirement::Fixed(4)),
            39,
        ),
        (AdditionalCostDefinition::SacrificeAttachedCreature, 40),
        (
            AdditionalCostDefinition::GainLife {
                recipient: TargetPredicate::OpponentPlayer,
                amount: crate::NumberExpr::Constant(5),
            },
            41,
        ),
        (AdditionalCostDefinition::ExileTopCardOfYourGraveyard, 42),
        (
            AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                card_types: Vec::new(),
                count: 4,
                exclude_source: false,
            },
            43,
        ),
        (
            AdditionalCostDefinition::PutSourceCounters {
                counter: crate::CounterKind::MinusOneMinusOne,
                count: 1,
            },
            44,
        ),
    ];
    for (cost, tag) in costs {
        let mut encoder = Encoder::default();
        super::super::additional_cost::encode(&mut encoder, &cost).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes[0], tag);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(
            super::super::additional_cost::decode(&mut decoder).unwrap(),
            cost
        );
        decoder.finish().unwrap();
    }
    assert!(matches!(
        super::super::additional_cost::decode(&mut Decoder::new(&[255]).unwrap()),
        Err(ArtifactError::UnknownTag { .. })
    ));
    for (name, tag) in [
        ("Plant", 12),
        ("Spirit", 16),
        ("Treasure", 18),
        ("Giant", 19),
    ] {
        assert_eq!(crate::characteristic_subtype_tag(name), Some(tag));
        assert_eq!(crate::characteristic_subtype_name(tag), Some(name));
    }
}

#[test]
fn merged_attachment_tags_preserve_count_subtype_and_capture_meanings() {
    use crate::{CharacteristicCount, TriggerCapture};
    for (count, tag) in [
        (CharacteristicCount::AllGraveyardCardTypes, 53),
        (
            CharacteristicCount::SourceControllerGraveyardCreatureCards,
            54,
        ),
        (CharacteristicCount::SourceControllerHandSize, 55),
        (CharacteristicCount::OtherCreaturesSharingCreatureType, 58),
        (CharacteristicCount::OtherControlledCreaturesSharingName, 59),
        (CharacteristicCount::AttachedEquipment, 60),
        (CharacteristicCount::OwnColors, 61),
    ] {
        assert_eq!(count.runtime_tag(), tag);
        assert_eq!(CharacteristicCount::from_runtime_tag(tag), Some(count));
    }
    assert_eq!(CharacteristicCount::from_runtime_tag(62), None);
    for (name, tag) in [
        ("Spirit", 16),
        ("Dragon", 17),
        ("Treasure", 18),
        ("Giant", 19),
        ("Zombie", 20),
        ("Assassin", 21),
        ("Mountain", 22),
        ("Forest", 23),
        ("Plains", 24),
        ("Island", 25),
        ("Swamp", 26),
    ] {
        assert_eq!(crate::characteristic_subtype_tag(name), Some(tag));
        assert_eq!(crate::characteristic_subtype_name(tag), Some(name));
    }
    assert_eq!(crate::characteristic_subtype_name(999_999), None);
    assert_eq!(TriggerCapture::SourceZoneChangeSuccessor.tag(), 22);
    assert_eq!(TriggerCapture::AttackingPlayer.tag(), 23);
}

#[test]
fn sacrifice_or_typed_mana_uses_new_tag_and_rejects_truncation() {
    let cost = AdditionalCostDefinition::SacrificePermanentOrPayMana {
        predicate: TargetPredicate::PermanentTypes(vec![CardTypeId::from_index(3)]),
        mana: crate::ManaCostExpr {
            symbols: vec![
                crate::ManaSymbol::Generic(3),
                crate::ManaSymbol::Kind(crate::ManaKind::Black),
            ],
        },
    };
    let mut encoder = Encoder::default();
    super::super::additional_cost::encode(&mut encoder, &cost).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes[0], 46);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut decoder).unwrap(),
        cost
    );
    decoder.finish().unwrap();
    assert!(super::super::additional_cost::decode(&mut Decoder::new(&[46]).unwrap()).is_err());
    let untap = AdditionalCostDefinition::UntapPermanentCount {
        count: 2,
        predicate: TargetPredicate::PermanentTypes(vec![CardTypeId::from_index(3)]),
    };
    let mut encoder = Encoder::default();
    super::super::additional_cost::encode(&mut encoder, &untap).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes[0], 45);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut decoder).unwrap(),
        untap
    );
    decoder.finish().unwrap();
    sacrifice_or_pay_cost_uses_its_own_stable_tag_and_round_trips();
}

#[test]
fn player_counter_activation_cost_round_trips_and_rejects_unknown_codes() {
    let cost = AdditionalCostDefinition::PayPlayerCounters {
        counter: crate::CounterKind::Energy,
        count: 3,
    };
    let mut encoder = Encoder::default();
    super::super::additional_cost::encode(&mut encoder, &cost).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes, [47, crate::CounterKind::Energy.tag(), 3, 0]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut decoder).unwrap(),
        cost
    );
    decoder.finish().unwrap();
    for invalid in [[255, 0, 0, 0], [47, 255, 0, 0]] {
        assert!(
            super::super::additional_cost::decode(&mut Decoder::new(&invalid).unwrap()).is_err()
        );
    }
}

#[test]
fn discard_hand_cost_round_trips_and_unknown_tag_is_refused() {
    let mut encoder = Encoder::default();
    super::super::additional_cost::encode(&mut encoder, &AdditionalCostDefinition::DiscardHand)
        .unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes, [48]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::additional_cost::decode(&mut decoder).unwrap(),
        AdditionalCostDefinition::DiscardHand
    );
    decoder.finish().unwrap();
    assert!(super::super::additional_cost::decode(&mut Decoder::new(&[255]).unwrap()).is_err());
}
