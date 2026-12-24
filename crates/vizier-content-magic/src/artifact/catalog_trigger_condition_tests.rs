use super::*;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, QueryKind, ValueType,
};

#[test]
fn ordered_source_query_and_optional_move_round_trip() {
    let source = Register::new(0, ValueType::Target);
    let mask = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::ConstInt {
                out: mask,
                value: 1,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectsAboveSourceByCardTypeCount,
                inputs: vec![source, mask],
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encode trigger condition");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("trigger condition decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decode trigger condition"),
        program
    );
    decoder.finish().expect("complete condition program");

    assert_eq!(ActionKind::from_tag(48), Some(ActionKind::MayMoveObject));
}

#[test]
fn zone_change_reason_filter_round_trips() {
    let trigger = TriggerDefinition {
        event: crate::TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        condition_program: None,
        observation_condition: None,
        intervening_condition: None,
        from_zone: Some(crate::AbilityZone::Battlefield),
        to_zone: Some(crate::AbilityZone::Graveyard),
        zone_change_reason: crate::ZoneChangeReasonFilter::NotSacrifice,
        object_filter: None,
        controller_scope: crate::TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: crate::TriggerSubject::Any,
        captures: Vec::new(),
    };
    super::persist_tests::assert_persist_and_gift_conditions_round_trip(&trigger);
    let mut encoder = Encoder::default();
    encode_trigger(&mut encoder, &trigger).expect("encode trigger");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("trigger decoder");
    assert_eq!(
        decode_trigger(&mut decoder, true).expect("decode trigger"),
        trigger
    );
    decoder.finish().expect("complete trigger");
}

#[test]
fn ability_resolution_source_counter_payment_round_trips() {
    let payment = crate::ResolutionPaymentDefinition {
        cost: crate::ResolutionPaymentCost::PerSourceCounter {
            cost: crate::CostExprId::from_index(2),
            counter: crate::CounterKind::Wind,
        },
        payer: crate::TriggerPlayer::OpponentOfAbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        preparation_program: Some(crate::ProgramId::from_index(4)),
        alternate_program: Some(crate::ProgramId::from_index(5)),
    };
    let mut encoder = Encoder::default();
    encode_resolution_payment(&mut encoder, Some(&payment)).expect("encode staged ability payment");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("staged ability payment decoder");
    assert_eq!(
        decode_resolution_payment(&mut decoder).expect("decode staged ability payment"),
        Some(payment)
    );
    decoder.finish().expect("complete staged ability payment");
}

#[test]
fn controlled_subtype_combat_damage_trigger_round_trips_with_distinct_ids() {
    let make = |subtype| TriggerDefinition {
        event: crate::TriggerEventKind::Damage,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        condition_program: None,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(crate::TargetPredicate::Player),
        controller_scope: crate::TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: crate::TriggerSubject::ControlledCreatureSubtypeCombatDamage(
            crate::SubtypeId::from_index(subtype),
        ),
        captures: Vec::new(),
    };
    let mut encodings = Vec::new();
    for subtype in [2, 9] {
        let trigger = make(subtype);
        let mut encoder = Encoder::default();
        encode_trigger(&mut encoder, &trigger).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_trigger(&mut decoder, true).unwrap(), trigger);
        decoder.finish().unwrap();
        for end in 0..bytes.len() {
            if let Ok(mut partial) = Decoder::new(&bytes[..end]) {
                assert!(
                    decode_trigger(&mut partial, true).is_err(),
                    "truncated at {end}"
                );
            }
        }
        encodings.push(bytes);
    }
    assert_ne!(encodings[0], encodings[1]);
}

#[test]
fn fixed_player_counter_resolution_payment_round_trips_and_refuses_unknown_tags() {
    let payment = crate::ResolutionPaymentDefinition {
        cost: crate::ResolutionPaymentCost::FixedPlayerCounters { counter: crate::CounterKind::Energy, amount: 2 },
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        preparation_program: None,
        alternate_program: None,
    };
    let mut encoder = Encoder::default();
    encode_resolution_payment(&mut encoder, Some(&payment)).unwrap();
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(decode_resolution_payment(&mut decoder).unwrap(), Some(payment));
    decoder.finish().unwrap();
    assert_eq!(bytes[1], 26);
    for index in [1, 2] {
        let mut invalid = bytes.clone();
        invalid[index] = 255;
        let mut decoder = Decoder::new(&invalid).unwrap();
        assert!(decode_resolution_payment(&mut decoder).is_err());
    }
}
