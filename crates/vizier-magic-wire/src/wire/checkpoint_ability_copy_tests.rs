use super::*;
use prost::Message;
use vizier_magic::state::{ObjectRole, PriorityState};
use vizier_magic::{AbilityActivation, PositionEdit, PuzzleCard, PuzzleSetup};
use vizier_protocol::vizier::{mtg::private::v2 as private, recipient::v1 as recipient};

fn stack(engine: &MagicEngine) -> Vec<vizier_core::ObjectId> {
    let flow = engine.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .to_vec()
}

fn pass(engine: &mut MagicEngine) {
    let PriorityState::Window { holder, .. } = engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .priority
    else {
        panic!("priority")
    };
    let mut command = player_meta(engine, holder, engine.state().revision().0 + 100);
    command.match_id = engine.match_id();
    let result = engine.submit(command, MagicCommand::PassPriority);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn fixture(triggered: bool) -> (MagicEngine, CardPack) {
    let cards = if triggered {
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006929","name":"Copy Witness","layout":"normal","mana_cost":"{0}","type_line":"Creature — Cleric","oracle_text":"When this creature enters, you gain 3 life.","power":"1","toughness":"1"}"#
    } else {
        ACTIVATED_CARDS
    };
    let pack = CardPack::from_json_lines(cards).unwrap();
    let definition = pack
        .id_for_name(if triggered {
            "Copy Witness"
        } else {
            "Checkpoint Device"
        })
        .unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([6; 16]),
        [21; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: if triggered {
                    ZoneKind::Hand
                } else {
                    ZoneKind::Battlefield
                },
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    if triggered {
        let object = object(&engine, definition, ZoneKind::Hand);
        assert!(matches!(
            engine.submit(meta(&engine, 1), MagicCommand::CastSpell { object }),
            MagicOutcome::Committed(_)
        ));
        pass(&mut engine);
        pass(&mut engine);
    } else {
        let source = object(&engine, definition, ZoneKind::Battlefield);
        let command = meta(&engine, 1);
        let MagicOutcome::Suspended(choice) = engine.submit(
            command,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        ) else {
            panic!("target")
        };
        assert!(matches!(
            engine.submit(
                command,
                choice.choose_single(Target::Player(PlayerId(1))).unwrap()
            ),
            MagicOutcome::Committed(_)
        ));
    }
    let ability = stack(&engine)[0];
    let mut draft = engine.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::CopyStackAbility {
                object: ability,
                controller: PlayerId(2),
            }],
        )
        .unwrap();
    (draft.fork(1, MatchId([7; 16])).unwrap(), pack)
}

#[test]
fn copied_abilities_round_trip_and_reject_old_versions() {
    for triggered in [false, true] {
        let (mut engine, pack) = fixture(triggered);
        let bytes = encode_checkpoint_bytes(&engine);
        let mut restored = decode_checkpoint_bytes(&bytes, pack.clone()).unwrap();
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );
        for slot in 0..3 {
            let mut old = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
            let header = old.state.as_mut().unwrap().header.as_mut().unwrap();
            match slot {
                0 => header.state_codec_version -= 1,
                1 => header.event_codec_version -= 1,
                _ => header.state_hash_profile -= 1,
            }
            assert!(decode_checkpoint_bytes(&old.encode_to_vec(), pack.clone()).is_err());
        }
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let bytes = crate::wire::encode_reference_graph(&graph).unwrap();
            assert_eq!(
                crate::wire::decode_reference_graph(&bytes, &pack).unwrap(),
                graph
            );
            for field in 0..2 {
                let mut old = recipient::ReferenceGraph::decode(bytes.as_slice()).unwrap();
                if field == 0 {
                    old.codec_version -= 1;
                } else {
                    old.graph_schema -= 1;
                }
                assert!(crate::wire::decode_reference_graph(&old.encode_to_vec(), &pack).is_err());
            }
        }
        let ids = stack(&restored);
        let ObjectRole::StackAbility(copy) = &restored.state().objects().get(ids[1]).unwrap().role
        else {
            panic!("copy")
        };
        assert!(copy.is_copy);
        for _ in 0..4 {
            pass(&mut engine);
            pass(&mut restored);
        }
        assert!(stack(&engine).is_empty());
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );
    }
}
