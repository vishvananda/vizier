//! Tribute's two public choices survive both recipients' wire and checkpoint boundaries.
use super::*;
use crate::legend_wire_support::{decision_meta, meta};
use vizier_magic::state::{GameInt, VariableId};
use vizier_magic::{Target, VariableSelection};

fn round_trip(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let view = view_for(engine, viewer);
        let bytes = encode_player_view(&view).unwrap();
        let restored = decode_player_view(&bytes, engine.card_pack()).unwrap();
        assert_eq!(restored, view);
        assert_eq!(encode_player_view(&restored).unwrap(), bytes);
    }
    let bytes = crate::encode_checkpoint_bytes(engine);
    let restored = crate::decode_checkpoint_bytes(&bytes, engine.card_pack().clone()).unwrap();
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
}

pub(crate) fn tribute_views_and_checkpoints_round_trip_both_decisions() {
    let json = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f104","name":"Generic Tribute Subject","layout":"normal","type_line":"Creature","mana_cost":"{0}","oracle_text":"Tribute 3\nWhen this creature enters, if tribute wasn't paid, you gain 4 life.","power":"2","toughness":"3"}"#;
    for paid in [0, 1] {
        let pack = CardPack::from_json_lines(json).unwrap();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([104; 16]),
            [104; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![PuzzleCard {
                    definition: pack.id_for_name("Generic Tribute Subject").unwrap(),
                    owner: PlayerId(1),
                    zone: ZoneKind::Hand,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                }],
            },
        )
        .unwrap();
        round_trip(&engine);
        let subject = crate::legend_wire_support::objects_in(
            &engine,
            &pack,
            ZoneKind::Hand,
            "00000000-0000-4000-8000-00000000f104",
        )[0];
        assert!(matches!(
            engine.submit(
                meta(&engine, PlayerId(1), 1),
                MagicCommand::CastSpell { object: subject }
            ),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            engine.submit(meta(&engine, PlayerId(1), 2), MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
        let outcome = engine.submit(meta(&engine, PlayerId(2), 3), MagicCommand::PassPriority);
        let MagicOutcome::Suspended(choice) = outcome else {
            panic!("{outcome:?}");
        };
        round_trip(&engine);
        let outcome = engine.submit(
            decision_meta(&engine, PlayerId(1)),
            choice.choose_single(Target::Player(PlayerId(2))).unwrap(),
        );
        let MagicOutcome::SuspendedVariables(choice) = outcome else {
            panic!("{outcome:?}");
        };
        round_trip(&engine);
        let outcome = engine.submit(
            decision_meta(&engine, PlayerId(2)),
            MagicCommand::ChooseVariables {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                variables: vec![VariableSelection {
                    variable: VariableId(0),
                    value: GameInt::new(paid),
                }],
            },
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        round_trip(&engine);
        if paid == 0 {
            assert!(matches!(
                engine.submit(meta(&engine, PlayerId(1), 4), MagicCommand::PassPriority),
                MagicOutcome::Committed(_)
            ));
            assert!(matches!(
                engine.submit(meta(&engine, PlayerId(2), 5), MagicCommand::PassPriority),
                MagicOutcome::Committed(_)
            ));
        }
        round_trip(&engine);
    }
}
