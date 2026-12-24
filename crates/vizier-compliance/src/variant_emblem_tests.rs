//! Opening emblems use the same triggered stack roots as other public objects.

use vizier_core::{MatchId, PlayerId};
use vizier_magic::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, SemanticObjectReference,
    state::{TopologyDescriptor, emblem::FixtureEmblem},
};

use crate::PlayerViewSession;
use crate::player_view_sequence_tests::{rebuild, submit};

#[test]
fn an_opening_emblem_triggers_and_rebuilds_for_both_recipients() {
    let players = [PlayerId(1), PlayerId(2)];
    let emblems = players.map(|player| (player, FixtureEmblem::ChandraAwakenedInferno));
    // The templates and two basic lands need no published set.
    let base = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/vertical-slice.vzc"
    ));
    let pack = crate::with_variant_emblem_templates(&CardPack::load(base, None).unwrap(), &emblems)
        .unwrap();
    let forest = pack.id_for_name("Forest").unwrap();
    let island = pack.id_for_name("Island").unwrap();
    let mut native = MagicEngine::new_with_hand_sizes(
        MatchId([44; 16]),
        [44; 32],
        pack.clone(),
        &TopologyDescriptor::standard_two_player(players, 20.into()),
        vec![
            (players[0], vec![forest; 12]),
            (players[1], vec![island; 12]),
        ],
        &[],
    )
    .unwrap()
    .with_fixture_emblems(&emblems)
    .unwrap();
    let mut recipient = checkpoint(&native);
    let mut client = PlayerViewSession::new(&recipient).unwrap();
    for player in players {
        submit(&mut native, player, MagicCommand::KeepOpeningHand);
        assert!(matches!(
            client
                .submit(&mut recipient, player, MagicCommand::KeepOpeningHand)
                .unwrap(),
            MagicOutcome::Committed(_),
        ));
    }
    let native = checkpoint(&native);
    assert_same_recipient_facts(&native, &recipient, players);
    for viewer in players {
        let mut root = client
            .read(&recipient, viewer, |view| {
                let graph = view.recipient().graph();
                assert!(graph.visible_other_hands.is_empty());
                let hand_definition = if viewer == players[0] { forest } else { island };
                assert!(!graph.recipient_hand.is_empty());
                assert!(
                    graph
                        .recipient_hand
                        .iter()
                        .all(|card| card.definition == hand_definition)
                );
                let mut emblems = graph.zones.iter().flat_map(|zone| &zone.emblems);
                let source = emblems.next().expect("first opening emblem");
                let other = emblems.next().expect("second opening emblem");
                assert_eq!((source.owner, other.owner), (players[0], players[1]));
                assert_ne!(source.handle, other.handle);
                assert!(emblems.next().is_none());
                let [stack] = graph.stack.as_slice() else {
                    panic!("one upkeep trigger: {:?}", graph.stack);
                };
                assert_eq!(
                    stack.references.source,
                    Some(SemanticObjectReference::Present(source.handle))
                );
                assert_eq!(view.view().stack[0].source, Some(source.handle.0));
                assert_eq!(
                    view.view().stack[0].source_definition,
                    Some(source.definition)
                );
                rebuild(&recipient, graph).unwrap()
            })
            .unwrap();
        for player in players {
            submit(&mut root, player, MagicCommand::PassPriority);
        }
        let after = root.semantic_reference_graph(viewer).unwrap();
        assert!(after.stack.is_empty());
        assert_eq!(after.players[0].life.get(), 19);
        assert_eq!(after.players[1].life.get(), 20);
    }
    let mut native = native;
    for player in players {
        submit(&mut native, player, MagicCommand::PassPriority);
        assert!(matches!(
            client
                .submit(&mut recipient, player, MagicCommand::PassPriority)
                .unwrap(),
            MagicOutcome::Committed(_),
        ));
    }
    assert_same_recipient_facts(&checkpoint(&native), &checkpoint(&recipient), players);
}

fn checkpoint(engine: &MagicEngine) -> MagicEngine {
    let bytes = vizier_magic_wire::encode_checkpoint_bytes(engine);
    let restored = vizier_magic_wire::decode_checkpoint_bytes(&bytes, engine.card_pack().clone())
        .expect("opening emblem production checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    restored
}

fn assert_same_recipient_facts(
    native: &MagicEngine,
    recipient: &MagicEngine,
    players: [PlayerId; 2],
) {
    for viewer in players {
        let expected = native.semantic_reference_graph(viewer).unwrap();
        let actual = recipient.semantic_reference_graph(viewer).unwrap();
        assert_eq!(
            actual, expected,
            "the two command paths differ for {viewer:?}"
        );
    }
}
