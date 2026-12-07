use super::*;

#[test]
fn optional_untap_checkpoint_round_trips() {
    let pack = fixture_pack();
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [1; 32],
        pack,
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![bolt, mountain]),
        ],
        2,
    )
    .expect("engine");
    let land = object(&engine, mountain, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let spell = object(&engine, bolt, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Suspended(_)
    ));
    let target = ObjectId::from_parts(43, 2);
    let mut expected = engine
        .serialization_record()
        .in_flight
        .expect("in-flight cast");
    expected.subject = InFlightSubject::TurnUntap(target);
    expected.decision_player = PlayerId(2);
    expected.stage = InFlightStage::TapStateChoice {
        target,
        optional_untap: Some(OptionalUntapProgress {
            constrained_choices: vec![ObjectId::from_parts(47, 1)],
            remaining: vec![ObjectId::from_parts(53, 4), ObjectId::from_parts(59, 2)],
            kept_tapped: vec![ObjectId::from_parts(41, 3)],
        }),
    };

    let decoded = decode_in_flight(encode_in_flight(&expected), MatchId([6; 16]))
        .expect("optional untap in-flight checkpoint");

    assert_eq!(decoded, expected);
}
