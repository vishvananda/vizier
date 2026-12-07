use super::*;

#[test]
fn in_flight_target_opponent_choice_round_trips_partial_targets() {
    let pack = CardPack::from_json_lines(ACTIVATED_CARDS).expect("activated pack");
    let device = pack.id_for_oracle(PINGER).expect("device");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [12; 32],
        pack,
        [(PlayerId(1), vec![device]), (PlayerId(2), vec![device])],
        1,
    )
    .expect("engine");
    let spell = object(&engine, device, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(meta(&engine, 2), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(
            player_meta(&engine, PlayerId(2), 3),
            MagicCommand::PassPriority
        ),
        MagicOutcome::Committed(_)
    ));
    let source = object(&engine, device, ZoneKind::Battlefield);
    assert!(matches!(
        engine.submit(
            meta(&engine, 4),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        ),
        MagicOutcome::Suspended(_)
    ));
    let mut expected = engine
        .serialization_record()
        .in_flight
        .expect("in-flight activation");
    expected.stage = InFlightStage::PlayerChoice {
        candidates: vec![PlayerId(2), PlayerId(3)],
        purpose: vizier_magic::PlayerChoicePurpose::TargetChooser(crate::state::StackChoices {
            sneak: None,
            sneak_defender: None,
            target_groups: vec![crate::state::TargetGroup {
                occurrence: crate::state::TargetOccurrenceId(1),
                restriction: crate::state::TargetSpecId(1),
                targets: vec![crate::state::TargetRef::Player(PlayerId(2))],
            }],
            ..crate::state::StackChoices::default()
        }),
    };

    let InFlightStage::PlayerChoice { purpose, .. } = &expected.stage else {
        panic!("player choice");
    };
    for purpose in [
        purpose.clone(),
        vizier_magic::PlayerChoicePurpose::ResolutionOpponent,
        vizier_magic::PlayerChoicePurpose::ResolutionNumber(crate::state::StackChoices::default()),
    ] {
        expected.stage = InFlightStage::PlayerChoice {
            candidates: vec![PlayerId(2), PlayerId(3)],
            purpose,
        };
        let decoded = decode_in_flight(encode_in_flight(&expected), MatchId([6; 16]))
            .expect("typed player-choice continuation");
        assert_eq!(decoded, expected);
    }
}
